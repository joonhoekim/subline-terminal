//! A program's output on its way to the terminal's parser: read from the PTY, looked through
//! by the scanner, and handed on with what the scanner wrote into it.

use crate::scan::{Found, Scan};

/// The program's output as the terminal reads it from `source`, looked through by [`Scan`].
pub struct Output<R> {
    pub source: R,
    scan: Scan,
    found: Option<Box<dyn FnMut(Found) + Send>>,
    raw: Vec<u8>,
    /// Scanned and not yet read by the terminal.
    pending: Vec<u8>,
}

impl<R> Output<R> {
    pub fn new(source: R) -> Self {
        Self { source, scan: Scan::default(), found: None, raw: Vec::new(), pending: Vec::new() }
    }

    /// Where what the output tells beside the terminal (notifications, the folder) goes.
    pub fn found_to(&mut self, f: impl FnMut(Found) + Send + 'static) {
        self.found = Some(Box::new(f));
    }
}

/// A reader of output that can tell it stopped between escapes and characters.
pub trait Quiet {
    fn quiet(&self) -> bool;
}

impl<R> Quiet for Output<R> {
    fn quiet(&self) -> bool {
        self.pending.is_empty() && self.scan.quiet()
    }
}

impl<R: std::io::Read> Output<R> {
    /// What the source has, `len` bytes at most, scanned into what is pending; how much came.
    fn take(&mut self, len: usize) -> std::io::Result<usize> {
        self.raw.resize(len.max(1), 0);
        let n = self.source.read(&mut self.raw)?;
        let found = &mut self.found;
        self.scan.feed(&self.raw[..n], &mut self.pending, &mut |f| {
            if let Some(found) = found {
                found(f);
            }
        });
        Ok(n)
    }

    /// What the source has now, kept for the terminal's next read.
    #[cfg(windows)]
    pub fn take_in(&mut self) -> std::io::Result<usize> {
        self.take(4096)
    }
}

impl<R: std::io::Read> std::io::Read for Output<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // An escape held back whole leaves nothing to give yet: read on.
        while self.pending.is_empty() {
            if self.take(buf.len())? == 0 {
                return Ok(0);
            }
        }
        let n = buf.len().min(self.pending.len());
        buf[..n].copy_from_slice(&self.pending[..n]);
        self.pending.drain(..n);
        Ok(n)
    }
}
