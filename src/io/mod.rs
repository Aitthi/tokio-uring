mod accept;

mod close;

mod connect;

mod fallocate;

mod fsync;

mod mkdir_at;

mod noop;
pub(crate) use noop::NoOp;

mod open;

mod read;

mod read_fixed;

mod readv;

mod recv_from;

mod recvmsg;

mod rename_at;

mod send_to;

mod send_zc;

mod sendmsg;

mod sendmsg_zc;

mod shared_fd;
pub(crate) use shared_fd::SharedFd;

mod socket;
pub(crate) use socket::Socket;

// glibc-only: the Statx op uses `libc::statx` (absent in musl libc). See fs/mod.rs.
#[cfg(target_env = "gnu")]
mod statx;

mod symlink;

mod unlink_at;

mod util;
// Only `fs::statx` consumes this re-export (other path ops use `super::util::cstr`
// directly), and statx is glibc-only — gate to avoid an unused-import warning on musl.
#[cfg(target_env = "gnu")]
pub(crate) use util::cstr;

pub(crate) mod write;

mod write_fixed;

mod writev;

mod writev_all;
pub(crate) use writev_all::writev_at_all;

// AsyncRead/AsyncWrite bridge for WebSocket on the uring runtime (brust tier-1).
pub(crate) mod poll_compat;
pub use poll_compat::PollIo;
