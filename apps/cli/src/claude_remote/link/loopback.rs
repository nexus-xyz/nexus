//! The hooks' link on Windows: a port on 127.0.0.1, and a token. The run writes both to a file in the CLI's runtime
//! folder, in the person's profile, which only they can read. A hook reads the file, connects and sends the token as
//! its first line. The run answers no call without it, so another program on the computer that finds the port cannot
//! answer an approval.

use std::io::{BufRead, Read, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub type Stream = TcpStream;
/// The file's extension.
pub const EXT: &str = "port";
/// The longest token line the run reads.
const MAX_TOKEN_LINE: u64 = 256;
/// How long a check for a live run waits for its port.
const PROBE: Duration = Duration::from_millis(500);

/// The run's port, taking calls without blocking.
pub struct Listener {
    listener: TcpListener,
    gate: Gate,
}

impl Listener {
    /// Listens on a port the system chooses, with a new token, and writes both to `path`.
    pub fn bind(path: &Path) -> std::io::Result<Listener> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let token = hex::encode(rand::random::<[u8; 32]>());
        std::fs::write(path, format!("{} {token}\n", listener.local_addr()?))?;
        Ok(Listener {
            listener,
            gate: Gate(Arc::from(token)),
        })
    }

    pub fn accept(&self) -> std::io::Result<Stream> {
        let (stream, _) = self.listener.accept()?;
        // A call is read and answered blocking, on its own thread.
        stream.set_nonblocking(false)?;
        Ok(stream)
    }

    pub fn gate(&self) -> Gate {
        self.gate.clone()
    }
}

/// The run's token, which each call names first.
#[derive(Clone)]
pub struct Gate(Arc<str>);

impl Gate {
    /// Whether the call's first line is the token.
    pub fn admits(&self, lines: &mut impl BufRead) -> bool {
        let mut line = String::new();
        if lines.by_ref().take(MAX_TOKEN_LINE).read_line(&mut line).is_err() {
            return false;
        }
        let named = line.trim_end_matches(['\r', '\n']).as_bytes();
        let token = self.0.as_bytes();
        // Every byte is compared, so the time taken does not tell how much of a guess was right.
        named.len() == token.len() && named.iter().zip(token).fold(0, |differ, (a, b)| differ | (a ^ b)) == 0
    }
}

/// The port and the token in the run's file at `path`.
fn read(path: &Path) -> Option<(SocketAddr, String)> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_TOKEN_LINE)
        .read_to_string(&mut text)
        .ok()?;
    let (address, token) = text.trim().split_once(' ')?;
    Some((address.parse().ok()?, token.to_string()))
}

/// Connects to the run named at `path`, and names its token.
pub fn connect(path: &Path) -> Option<Stream> {
    let (address, token) = read(path)?;
    let mut stream = TcpStream::connect(address).ok()?;
    stream.write_all(format!("{token}\n").as_bytes()).ok()?;
    Some(stream)
}

/// Whether a run listens at the port its file at `path` names.
pub fn live(path: &Path) -> bool {
    read(path).is_some_and(|(address, _)| TcpStream::connect_timeout(&address, PROBE).is_ok())
}

/// Whether `meta` is a file's: the run's file is a plain one.
pub fn shaped(meta: &std::fs::Metadata) -> bool {
    meta.is_file()
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;

    use super::*;

    #[test]
    fn a_call_is_admitted_only_with_the_run_s_token() {
        let dir = std::env::temp_dir().join(format!("nexus-link-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(format!("claude.{EXT}"));
        let listener = Listener::bind(&path).expect("bind");

        let hook = connect(&path).expect("connect");
        let accepted = loop {
            match listener.accept() {
                Ok(stream) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("accept: {error}"),
            }
        };
        assert!(listener.gate().admits(&mut BufReader::new(accepted)));
        drop(hook);

        let (address, token) = read(&path).expect("the run's file");
        for guess in [String::new(), "0".repeat(token.len()), format!("{token}0")] {
            let mut stranger = TcpStream::connect(address).expect("connect");
            stranger.write_all(format!("{guess}\n").as_bytes()).expect("write");
            let accepted = loop {
                if let Ok(stream) = listener.accept() {
                    break stream;
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            assert!(!listener.gate().admits(&mut BufReader::new(accepted)), "{guess:?}");
        }

        assert!(live(&path), "a run listens");
        drop(listener);
        assert!(!live(&path), "nothing listens once the run ended");
        let _ = std::fs::remove_dir_all(dir);
    }
}
