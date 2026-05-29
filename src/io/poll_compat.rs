//! Poll-based `AsyncRead`/`AsyncWrite` over a tokio-uring TCP fd.
//!
//! tokio-uring is completion-based and its `TcpStream` does not implement
//! tokio's readiness-based `AsyncRead`/`AsyncWrite`. `tokio-tungstenite`
//! (`WebSocketStream::from_raw_socket`) needs `S: AsyncRead + AsyncWrite +
//! Unpin`. [`PollIo`] bridges the two so WebSocket works on the uring runtime.
//!
//! Feasible because the `Read`/`Write` ops hold an **owned `SharedFd` clone**
//! (not a borrow of the stream), so an in-flight op is a self-contained future
//! that can be stored across polls. Submitting an op needs the thread-local
//! driver `CONTEXT`, which is present because the WS task runs on the
//! `tokio_uring` runtime thread (`tokio_uring::spawn`). The adapter is `!Send`
//! (holds an `Rc`-backed `SharedFd`) — fine: `from_raw_socket` requires
//! `AsyncRead + AsyncWrite + Unpin`, not `Send`. — Aitthi/tokio-uring brust-0.5

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use crate::io::write::UnsubmittedWrite;
use crate::io::SharedFd;
use crate::runtime::driver::op::Op;
use crate::BufResult;

/// A boxed, self-contained (owns its `SharedFd` clone + buffer) in-flight op
/// future. `Pin<Box<_>>` is always `Unpin`, keeping [`PollIo`] `Unpin`.
type IoFut = Pin<Box<dyn Future<Output = BufResult<usize, Vec<u8>>>>>;

/// Max bytes requested per uring read submission.
const READ_CAP: usize = 64 * 1024;

/// `AsyncRead + AsyncWrite + Unpin` view over a uring TCP fd. Construct via
/// [`crate::net::TcpStream::into_poll_io`].
pub struct PollIo {
    fd: SharedFd,
    read: Option<IoFut>,
    write: Option<IoFut>,
    /// Bytes a completed read produced beyond the caller's `ReadBuf` capacity,
    /// drained first on the next `poll_read`. Keeps the bridge correct if a
    /// later `poll_read` offers a smaller buffer than the one that sized the op.
    read_leftover: Vec<u8>,
}

impl PollIo {
    pub(crate) fn new(fd: SharedFd) -> Self {
        Self {
            fd,
            read: None,
            write: None,
            read_leftover: Vec::new(),
        }
    }
}

impl AsyncRead for PollIo {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let me = self.get_mut();

        // 1. Serve any leftover from a prior oversized read first.
        if !me.read_leftover.is_empty() {
            let n = me.read_leftover.len().min(buf.remaining());
            buf.put_slice(&me.read_leftover[..n]);
            me.read_leftover.drain(..n);
            return Poll::Ready(Ok(()));
        }
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }

        // 2. Submit a read op if none is in flight (CONTEXT present on the
        //    uring thread). Op owns a SharedFd clone + the Vec — no self-borrow.
        if me.read.is_none() {
            let cap = buf.remaining().min(READ_CAP);
            let op = match Op::read_at(&me.fd.clone(), vec![0u8; cap], 0) {
                Ok(op) => op,
                Err(e) => return Poll::Ready(Err(e)),
            };
            me.read = Some(Box::pin(op));
        }

        // 3. Drive the in-flight op. Re-poll the SAME op (do not resubmit).
        let fut = me.read.as_mut().unwrap();
        match fut.as_mut().poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready((res, owned)) => {
                me.read = None;
                let n = res?;
                let take = n.min(buf.remaining());
                buf.put_slice(&owned[..take]);
                if take < n {
                    me.read_leftover.extend_from_slice(&owned[take..n]);
                }
                Poll::Ready(Ok(()))
            }
        }
    }
}

impl AsyncWrite for PollIo {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let me = self.get_mut();

        // Submit a write of an owned snapshot if none is in flight. On a Pending
        // retry the caller passes the same buffer; we ignore it and re-poll the
        // existing op (write.is_some), then report the byte count once.
        if me.write.is_none() {
            if buf.is_empty() {
                return Poll::Ready(Ok(0));
            }
            let unsub = UnsubmittedWrite::write_at(&me.fd.clone(), buf.to_vec(), 0);
            me.write = Some(Box::pin(unsub.submit()));
        }

        let fut = me.write.as_mut().unwrap();
        match fut.as_mut().poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready((res, _owned)) => {
                me.write = None;
                Poll::Ready(res)
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // Each poll_write submits its own write op; nothing is buffered here.
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        // tungstenite sends the WS Close frame via poll_write before shutdown;
        // the fd is closed when the owning SharedFd drops. Best-effort no-op.
        Poll::Ready(Ok(()))
    }
}
