//! How the hooks reach the run. On Unix, a Unix socket in the CLI's runtime folder, which only the person can open.
//! On Windows, a port on 127.0.0.1 (`loopback.rs`): a hook names the run's token first, and the run takes no call
//! without it.
//!
//! Each is named by a path the hook gets as its argument: the socket, or the file that holds the port and the token.

#[cfg(any(windows, test))]
pub mod loopback;

#[cfg(windows)]
pub use loopback::{EXT, Gate, Listener, Stream, connect, live, shaped};
#[cfg(unix)]
pub use socket::{EXT, Gate, Listener, Stream, connect, live, shaped};

#[cfg(unix)]
mod socket {
    use std::io::BufRead;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;

    pub type Stream = UnixStream;
    /// The socket's extension.
    pub const EXT: &str = "sock";

    /// The run's socket, at mode 0600, taking calls without blocking.
    pub struct Listener(UnixListener);

    impl Listener {
        pub fn bind(path: &Path) -> std::io::Result<Listener> {
            use std::os::unix::fs::PermissionsExt as _;
            let listener = UnixListener::bind(path)?;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
            listener.set_nonblocking(true)?;
            Ok(Listener(listener))
        }

        pub fn accept(&self) -> std::io::Result<Stream> {
            self.0.accept().map(|(stream, _)| stream)
        }

        pub fn gate(&self) -> Gate {
            Gate
        }
    }

    /// A socket's caller needs nothing more: only the person can open it.
    #[derive(Clone)]
    pub struct Gate;

    impl Gate {
        pub fn admits(&self, _: &mut impl BufRead) -> bool {
            true
        }
    }

    pub fn connect(path: &Path) -> Option<Stream> {
        UnixStream::connect(path).ok()
    }

    /// Whether a run listens at `path`.
    pub fn live(path: &Path) -> bool {
        UnixStream::connect(path).is_ok()
    }

    /// Whether `meta` is a socket's.
    pub fn shaped(meta: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::FileTypeExt as _;
        meta.file_type().is_socket()
    }
}
