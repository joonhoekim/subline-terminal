//! A connection whose other end stops reading ends. The headers and the body of a request have
//! their times, but an answer nobody reads would wait for ever, and keep one of the places.

use std::{
    io::{self, IoSlice},
    pin::Pin,
    task::{Context, Poll, ready},
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    time::{Sleep, sleep},
};

pub struct Unread {
    stream: TcpStream,
    within: Duration,
    /// When what waits to be written has waited too long.
    late: Option<Pin<Box<Sleep>>>,
}

impl Unread {
    /// `stream`, failing once nothing could be written to it for `within`.
    pub fn new(stream: TcpStream, within: Duration) -> Self {
        Self { stream, within, late: None }
    }

    fn timed(&mut self, cx: &mut Context<'_>, wrote: Poll<io::Result<usize>>) -> Poll<io::Result<usize>> {
        if wrote.is_ready() {
            self.late = None;
            return wrote;
        }
        let within = self.within;
        ready!(self.late.get_or_insert_with(|| Box::pin(sleep(within))).as_mut().poll(cx));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for Unread {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Unread {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let wrote = Pin::new(&mut self.stream).poll_write(cx, buf);
        self.timed(cx, wrote)
    }

    fn poll_write_vectored(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bufs: &[IoSlice<'_>]) -> Poll<io::Result<usize>> {
        let wrote = Pin::new(&mut self.stream).poll_write_vectored(cx, bufs);
        self.timed(cx, wrote)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        time::timeout,
    };

    use super::*;

    #[tokio::test]
    async fn an_answer_nobody_reads_ends_and_one_that_is_read_goes_on() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut reader = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let mut stream = Unread::new(listener.accept().await.unwrap().0, Duration::from_millis(200));
        let read = async {
            let mut buf = vec![0; 1 << 20];
            reader.read_exact(&mut buf).await.unwrap();
        };
        let (wrote, ()) = tokio::join!(stream.write_all(&[7; 1 << 20]), read);
        wrote.unwrap();
        let forever = async {
            loop {
                if let Err(e) = stream.write_all(&[7; 1 << 16]).await {
                    return e;
                }
            }
        };
        let e = timeout(subline_terminal_testkit::WITHIN, forever).await.expect("it ends");
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        drop(reader);
    }
}
