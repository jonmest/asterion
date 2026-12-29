//! A connection whose answer is read also after the server took no more of the request. A server that refuses a body,
//! as with 413, often sends its answer and closes the connection at once. The next part of the body cannot be written
//! then, but the answer is here already, and `curl` and the client of Go give it. hyper would end the connection with
//! the first write that fails, and the answer would be lost.

use std::io::{self, ErrorKind, IoSlice};
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// A connection that takes the rest of a request and drops it, once the server closed it. Reading says what became of
/// the request: it gives the answer, or the end.
pub(crate) struct Lasting<S> {
    stream: S,
    is_over: bool,
}

impl<S> Lasting<S> {
    pub(crate) fn new(stream: S) -> Lasting<S> {
        Lasting {
            stream,
            is_over: false,
        }
    }

    /// The result of a write, in whose place `dropped` stands if the server takes nothing more.
    fn after<T>(&mut self, written: io::Result<T>, dropped: T) -> io::Result<T> {
        written.or_else(|error| {
            let is_closed = matches!(
                error.kind(),
                ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
            );
            if !is_closed {
                return Err(error);
            }
            self.is_over = true;
            Ok(dropped)
        })
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Lasting<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_read(context, buffer)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Lasting<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if this.is_over {
            return Poll::Ready(Ok(bytes.len()));
        }
        let written = Pin::new(&mut this.stream).poll_write(context, bytes);
        written.map(|written| this.after(written, bytes.len()))
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let all = parts.iter().map(|part| part.len()).sum();
        if this.is_over {
            return Poll::Ready(Ok(all));
        }
        let written = Pin::new(&mut this.stream).poll_write_vectored(context, parts);
        written.map(|written| this.after(written, all))
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.is_over {
            return Poll::Ready(Ok(()));
        }
        let flushed = Pin::new(&mut this.stream).poll_flush(context);
        flushed.map(|flushed| this.after(flushed, ()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.is_over {
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.stream).poll_shutdown(context)
    }
}
