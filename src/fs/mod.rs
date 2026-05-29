//! Filesystem manipulation operations.

mod directory;
pub use directory::create_dir;
pub use directory::remove_dir;

mod create_dir_all;
pub use create_dir_all::create_dir_all;
pub use create_dir_all::DirBuilder;

mod file;
pub use file::remove_file;
pub use file::rename;
pub use file::File;

mod open_options;
pub use open_options::OpenOptions;

// statx (and the `Statx` op) reference `libc::statx` / `libc::STATX_*`, which the
// musl `libc` bindings don't expose. brust (the consumer of this fork) uses only
// `net`, never `fs::statx`, so gate the statx surface to glibc. See brust's
// Linux-tier-1 spec. — Aitthi/tokio-uring brust-0.5
#[cfg(target_env = "gnu")]
mod statx;
#[cfg(target_env = "gnu")]
pub use statx::is_dir_regfile;
#[cfg(target_env = "gnu")]
pub use statx::statx;
#[cfg(target_env = "gnu")]
pub use statx::StatxBuilder;

mod symlink;
pub use symlink::symlink;
