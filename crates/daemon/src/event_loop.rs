//! The loop that reads a session's PTY into its terminal and writes what is typed to it:
//! alacritty_terminal 0.26's `event_loop.rs` (Apache-2.0, The Alacritty Project), with what was
//! parsed handed on while the terminal is still locked, so a client taking the output as bytes
//! from a dump on misses nothing and gets nothing twice; a program's end told after its last
//! output is read; and graphics commands taken out and done to the terminal as it stands where
//! they come. The Apache license is in `LICENSES/Apache-2.0.txt`.

use std::{
    borrow::Cow,
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    num::NonZeroUsize,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use alacritty_terminal::{
    event::{Event, EventListener, OnResize},
    event_loop::Msg,
    sync::FairMutex,
    term::Term,
    thread,
    tty::{ChildEvent, EventedPty},
    vte::ansi,
};
use polling::{Event as PollingEvent, Events, PollMode, Poller};

use crate::{output::Quiet, pictures, pty, screen::Writer};

const READ_BUFFER_SIZE: usize = 0x10_0000;
/// Told to stop in the middle of an escape or a character, it reads on this long for the rest:
/// what it holds is lost when it stops, and the next reader would take the rest as text.
const STOP_WAIT: Duration = Duration::from_millis(200);
/// Read at most this much while the terminal is locked.
const MAX_LOCKED_READ: usize = u16::MAX as usize;

/// What the terminal just parsed, and how many bytes so far the parser holds back unapplied (a
/// synchronized update); called with the terminal locked.
pub type Parsed = Box<dyn FnMut(&[u8], usize) + Send>;

/// A graphics command's body, to do to the terminal, which is locked.
pub type Graphics<U> = Box<dyn FnMut(&mut Term<U>, pictures::Format, &[u8]) + Send>;

pub struct EventLoop<T: EventedPty, U: EventListener> {
    poll: Arc<Poller>,
    pty: T,
    rx: PeekableReceiver<Msg>,
    tx: Sender<Msg>,
    terminal: Arc<FairMutex<Term<U>>>,
    event_proxy: U,
    parsed: Parsed,
    graphics: Graphics<U>,
}

impl<T, U> EventLoop<T, U>
where
    T: EventedPty + OnResize + Send + 'static,
    T::Reader: Quiet,
    U: EventListener + Send + 'static,
{
    pub fn new(terminal: Arc<FairMutex<Term<U>>>, event_proxy: U, pty: T, parsed: Parsed, graphics: Graphics<U>) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let poll = Poller::new()?.into();
        Ok(Self { poll, pty, tx, rx: PeekableReceiver::new(rx), terminal, event_proxy, parsed, graphics })
    }

    pub fn channel(&self) -> EventLoopSender {
        EventLoopSender { sender: self.tx.clone(), poller: self.poll.clone() }
    }

    /// False when told to shut down.
    fn drain_recv_channel(&mut self, state: &mut State) -> bool {
        while let Some(msg) = self.rx.recv() {
            match msg {
                Msg::Input(input) => state.write_list.push_back(input),
                Msg::Resize(window_size) => self.pty.on_resize(window_size),
                Msg::Shutdown => return false,
            }
        }
        true
    }

    fn pty_read(&mut self, state: &mut State, buf: &mut [u8]) -> io::Result<()> {
        let mut unprocessed = 0;
        let mut processed = 0;

        // The next lock is the reader's.
        let _terminal_lease = Some(self.terminal.lease());
        let mut terminal = None;

        loop {
            match self.pty.reader().read(&mut buf[unprocessed..]) {
                // Windows and macOS read this once nothing more is to be read.
                Ok(0) if unprocessed == 0 => break,
                Ok(got) => unprocessed += got,
                Err(err) => match err.kind() {
                    ErrorKind::Interrupted | ErrorKind::WouldBlock => {
                        if unprocessed == 0 {
                            break;
                        }
                    }
                    _ => return Err(err),
                },
            }

            let terminal = match &mut terminal {
                Some(terminal) => terminal,
                None => terminal.insert(match self.terminal.try_lock_unfair() {
                    None if unprocessed >= READ_BUFFER_SIZE => self.terminal.lock_unfair(),
                    None => continue,
                    Some(terminal) => terminal,
                }),
            };

            let mut rest = &buf[..unprocessed];
            while let Some(piece) = state.pictures.next(&mut rest) {
                match piece {
                    pictures::Piece::Text(text) => state.parser.advance(&mut Writer(terminal), text),
                    pictures::Piece::Command(format, body) => {
                        // What a synchronized update holds back comes before the picture.
                        if state.parser.sync_timeout().sync_timeout().is_some() {
                            state.parser.stop_sync(&mut Writer(terminal));
                        }
                        // The parser never saw the command: it is where the command's end leaves it.
                        state.parser.advance(&mut Writer(terminal), b"\x1b\\");
                        (self.graphics)(terminal, format, &body);
                    }
                }
            }
            (self.parsed)(&buf[..unprocessed], state.parser.sync_bytes_count());

            processed += unprocessed;
            unprocessed = 0;

            if processed >= MAX_LOCKED_READ {
                break;
            }
        }

        // A redraw, unless all of it waits in a synchronized update.
        if state.parser.sync_bytes_count() < processed && processed > 0 {
            self.event_proxy.send_event(Event::Wakeup);
        }

        Ok(())
    }

    fn pty_write(&mut self, state: &mut State) -> io::Result<()> {
        state.ensure_next();

        'write_many: while let Some(mut current) = state.take_current() {
            'write_one: loop {
                match self.pty.writer().write(current.remaining_bytes()) {
                    Ok(0) => {
                        state.set_current(Some(current));
                        break 'write_many;
                    }
                    Ok(n) => {
                        current.advance(n);
                        if current.finished() {
                            state.goto_next();
                            break 'write_one;
                        }
                    }
                    Err(err) => {
                        state.set_current(Some(current));
                        match err.kind() {
                            ErrorKind::Interrupted | ErrorKind::WouldBlock => break 'write_many,
                            _ => return Err(err),
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// What a stopped loop was given and did not write to the program; a size it was given is set.
    #[cfg(unix)]
    pub fn unsent(&mut self, state: &mut State) -> Vec<u8> {
        let mut bytes = state.take_current().map_or(Vec::new(), |w| w.remaining_bytes().to_vec());
        state.write_list.drain(..).for_each(|b| bytes.extend_from_slice(&b));
        while let Some(msg) = self.rx.recv() {
            match msg {
                Msg::Input(b) => bytes.extend_from_slice(&b),
                Msg::Resize(size) => self.pty.on_resize(size),
                Msg::Shutdown => {}
            }
        }
        bytes
    }

    fn quiet(&mut self, state: &State) -> bool {
        self.pty.reader().quiet() && state.pictures.quiet()
    }

    pub fn spawn(mut self) -> JoinHandle<(Self, State)> {
        thread::spawn_named("PTY reader", move || {
            let mut state = State::default();
            let mut buf = vec![0u8; READ_BUFFER_SIZE];

            let mut poll_opts = PollMode::Level;
            let mut interest = PollingEvent::readable(0);

            // Safety: the PTY's sources live as long as the loop, which deregisters them last.
            if let Err(err) = unsafe { self.pty.register(&self.poll, interest, poll_opts) } {
                eprintln!("subline-terminald: event loop registration: {err}");
                return (self, state);
            }

            let mut events = Events::with_capacity(NonZeroUsize::new(1024).unwrap());
            let mut stop_by = None;

            'event_loop: loop {
                if let Some(by) = stop_by {
                    // What the reader holds beyond the read goes first.
                    if !self.quiet(&state) {
                        let _ = self.pty_read(&mut state, &mut buf);
                    }
                    if self.quiet(&state) || Instant::now() >= by {
                        break;
                    }
                }

                let handler = state.parser.sync_timeout();
                let mut timeout = handler.sync_timeout().map(|st| st.saturating_duration_since(Instant::now()));
                if let Some(by) = stop_by {
                    let left = by.saturating_duration_since(Instant::now());
                    timeout = Some(timeout.map_or(left, |t| t.min(left)));
                }

                events.clear();
                if let Err(err) = self.poll.wait(&mut events, timeout) {
                    match err.kind() {
                        ErrorKind::Interrupted => continue,
                        _ => {
                            eprintln!("subline-terminald: event loop polling: {err}");
                            break 'event_loop;
                        }
                    }
                }

                // A synchronized update timed out.
                if events.is_empty() && self.rx.peek().is_none() {
                    if state.parser.sync_timeout().sync_timeout().is_none_or(|t| t > Instant::now()) {
                        continue;
                    }
                    let mut terminal = self.terminal.lock();
                    state.parser.stop_sync(&mut Writer(&mut terminal));
                    (self.parsed)(&[], 0);
                    drop(terminal);
                    self.event_proxy.send_event(Event::Wakeup);
                    continue;
                }

                if !self.drain_recv_channel(&mut state) {
                    stop_by.get_or_insert(Instant::now() + STOP_WAIT);
                }

                for event in events.iter() {
                    match event.key {
                        pty::CHILD => {
                            if let Some(ChildEvent::Exited(status)) = self.pty.next_child_event() {
                                let _ = self.pty_read(&mut state, &mut buf);
                                if let Some(status) = status {
                                    self.event_proxy.send_event(Event::ChildExit(status));
                                }
                                self.terminal.lock().exit();
                                self.event_proxy.send_event(Event::Wakeup);
                                break 'event_loop;
                            }
                        }

                        pty::READ_WRITE => {
                            // Linux says the program's side is closed, and a level poll says it
                            // again at once for as long as the program lives on without its
                            // terminal: from here it is told only of what changes, until that
                            // side is open again.
                            if event.is_interrupt() {
                                if cfg!(target_os = "linux") && poll_opts == PollMode::Level {
                                    poll_opts = PollMode::Edge;
                                    self.pty.reregister(&self.poll, interest, poll_opts).unwrap();
                                }
                                continue;
                            }
                            if poll_opts == PollMode::Edge {
                                poll_opts = PollMode::Level;
                                self.pty.reregister(&self.poll, interest, poll_opts).unwrap();
                            }

                            if event.readable
                                && let Err(err) = self.pty_read(&mut state, &mut buf)
                            {
                                // Linux's master reads EIO once the program's side hangs up:
                                // the exit comes next.
                                #[cfg(target_os = "linux")]
                                if err.raw_os_error() == Some(libc::EIO) {
                                    continue;
                                }

                                eprintln!("subline-terminald: reading the PTY: {err}");
                                break 'event_loop;
                            }

                            if event.writable
                                && let Err(err) = self.pty_write(&mut state)
                            {
                                // Nobody is left to write to. When the program's side hung up,
                                // its end is still to come and tells of it.
                                if !hung_up(&err) {
                                    eprintln!("subline-terminald: writing the PTY: {err}");
                                }
                                state.writing = None;
                                state.write_list.clear();
                            }
                        }
                        _ => (),
                    }
                }

                let needs_write = state.needs_write();
                if needs_write != interest.writable {
                    interest.writable = needs_write;
                    self.pty.reregister(&self.poll, interest, poll_opts).unwrap();
                }
            }

            // What a synchronized update holds back is drawn: the terminal is all there is of it now.
            if state.parser.sync_timeout().sync_timeout().is_some() {
                let mut terminal = self.terminal.lock();
                state.parser.stop_sync(&mut Writer(&mut terminal));
                (self.parsed)(&[], 0);
            }

            let _ = self.pty.deregister(&self.poll);

            (self, state)
        })
    }
}

struct Writing {
    source: Cow<'static, [u8]>,
    written: usize,
}

#[derive(Clone)]
pub struct EventLoopSender {
    sender: Sender<Msg>,
    poller: Arc<Poller>,
}

impl EventLoopSender {
    pub fn send(&self, msg: Msg) -> io::Result<()> {
        self.sender.send(msg).map_err(|_| io::Error::other("the event loop is gone"))?;
        self.poller.notify()
    }
}

#[derive(Default)]
pub struct State {
    write_list: VecDeque<Cow<'static, [u8]>>,
    writing: Option<Writing>,
    parser: ansi::Processor,
    pictures: pictures::Split,
}

impl State {
    fn ensure_next(&mut self) {
        if self.writing.is_none() {
            self.goto_next();
        }
    }

    fn goto_next(&mut self) {
        self.writing = self.write_list.pop_front().map(Writing::new);
    }

    fn take_current(&mut self) -> Option<Writing> {
        self.writing.take()
    }

    fn needs_write(&self) -> bool {
        self.writing.is_some() || !self.write_list.is_empty()
    }

    fn set_current(&mut self, new: Option<Writing>) {
        self.writing = new;
    }
}

impl Writing {
    fn new(c: Cow<'static, [u8]>) -> Writing {
        Writing { source: c, written: 0 }
    }

    fn advance(&mut self, n: usize) {
        self.written += n;
    }

    fn remaining_bytes(&self) -> &[u8] {
        &self.source[self.written..]
    }

    fn finished(&self) -> bool {
        self.written >= self.source.len()
    }
}

struct PeekableReceiver<T> {
    rx: Receiver<T>,
    peeked: Option<T>,
}

impl<T> PeekableReceiver<T> {
    fn new(rx: Receiver<T>) -> Self {
        Self { rx, peeked: None }
    }

    fn peek(&mut self) -> Option<&T> {
        if self.peeked.is_none() {
            self.peeked = self.rx.try_recv().ok();
        }
        self.peeked.as_ref()
    }

    fn recv(&mut self) -> Option<T> {
        if self.peeked.is_some() {
            self.peeked.take()
        } else {
            match self.rx.try_recv() {
                Err(TryRecvError::Disconnected) => panic!("event loop channel closed"),
                res => res.ok(),
            }
        }
    }
}

/// Whether a write to the PTY failed because the program's side is closed: the program ended
/// or closed its terminal, which its exit tells of, so it is not an error to report. Linux's
/// master does not fail then: it takes what is written, for a program that opens that side
/// again.
#[cfg(unix)]
fn hung_up(err: &io::Error) -> bool {
    err.raw_os_error() == Some(libc::EIO)
}

/// A ConPTY's pipe closed with its program: the same.
#[cfg(windows)]
fn hung_up(err: &io::Error) -> bool {
    err.kind() == ErrorKind::BrokenPipe
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs::File, io::Write, os::fd::FromRawFd};

    use super::hung_up;

    /// A PTY: its master, and the program's side.
    fn pty() -> (File, File) {
        let (mut master, mut program) = (0, 0);
        // Safety: openpty fills the two fds given, which the files below own from then on.
        let opened = unsafe { libc::openpty(&mut master, &mut program, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        assert_eq!(opened, 0);
        // Safety: the fds are open and owned by nothing else.
        unsafe { (File::from_raw_fd(master), File::from_raw_fd(program)) }
    }

    #[test]
    fn the_failure_of_a_write_to_a_pty_whose_program_closed_its_side_is_a_hang_up_and_another_is_not() {
        assert!(hung_up(&std::io::Error::from_raw_os_error(libc::EIO)));
        assert!(!hung_up(&std::io::Error::from_raw_os_error(libc::EBADF)));
        let (mut master, program) = pty();
        master.write_all(b"typed\n").expect("the program's side is open");
        drop(program);
        let written = master.write_all(b"typed\n");
        if cfg!(target_os = "linux") {
            written.expect("Linux takes it");
        } else {
            let err = written.expect_err("nobody to write to");
            assert!(hung_up(&err), "{err}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn on_linux_what_is_written_once_the_program_closed_its_side_is_read_by_the_one_that_opens_it_next() {
        use std::{
            io::Read,
            os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
        };

        let (mut master, program) = pty();
        let mut name = [0; 64];
        // Safety: the name is written into a buffer as long as the length given.
        assert_eq!(unsafe { libc::ptsname_r(master.as_raw_fd(), name.as_mut_ptr(), name.len()) }, 0);
        // Safety: ptsname_r ended the name it wrote with a NUL.
        let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_str().unwrap().to_owned();
        drop(program);
        master.write_all(b"typed\n").expect("Linux takes it");
        // Not waited for, and not this process's terminal.
        let mut next = File::options().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY).open(path).unwrap();
        let mut read = [0; 16];
        let n = next.read(&mut read).expect("the line is there");
        assert_eq!(&read[..n], b"typed\n");
    }
}
