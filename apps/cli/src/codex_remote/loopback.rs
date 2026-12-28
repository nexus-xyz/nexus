//! The run's app-server on Windows. Codex's TUI joins a server there only by WebSocket, so the server listens on
//! 127.0.0.1 and takes a client only with the run's token (`--ws-auth capability-token`). The token is in a file in
//! the CLI's runtime folder, which only the person can read. The TUI gets it in its environment (`TOKEN_ENV`), and the
//! CLI's client sends it as a bearer token. Another program on the computer can reach the port, but not without the
//! token.

/// The URL in the app-server's line `listening on: ws://127.0.0.1:PORT`, which it writes on standard error once it
/// listens on the port the system chose.
pub(super) fn listening(line: &str) -> Option<String> {
    let url = line.trim().strip_prefix("listening on: ")?;
    let port = url.strip_prefix("ws://127.0.0.1:")?;
    (!port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit())).then(|| url.to_string())
}

/// Starts the server with `command` (`codex app-server`, its environment and folder) on a port the system chooses, with
/// a new token in `file`, and waits until it listens.
#[cfg(windows)]
pub(super) fn start(
    mut command: std::process::Command,
    args: &[String],
    file: std::path::PathBuf,
) -> Result<super::Server, String> {
    use std::io::BufRead as _;
    use std::sync::mpsc::{RecvTimeoutError, channel};

    let token = hex::encode(rand::random::<[u8; 32]>());
    std::fs::write(&file, &token).map_err(|_| "the app-server's token could not be written".to_string())?;
    let spawned = command
        .args([
            "--listen",
            "ws://127.0.0.1:0",
            "--ws-auth",
            "capability-token",
            "--ws-token-file",
        ])
        .arg(&file)
        .args(args)
        .stderr(std::process::Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(_) => {
            let _ = std::fs::remove_file(&file);
            return Err("Codex's app-server did not start".into());
        }
    };
    // Read to its end, so the server never waits on a full pipe.
    let (found, heard) = channel();
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(url) = listening(&line) {
                    let _ = found.send(url);
                }
            }
        });
    }
    let mut server = super::Server {
        child,
        endpoint: super::Endpoint::Loopback {
            url: String::new(),
            token: token.clone(),
        },
        file,
    };
    let started = std::time::Instant::now();
    loop {
        match heard.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(url) => {
                server.endpoint = super::Endpoint::Loopback { url, token };
                return Ok(server);
            }
            Err(RecvTimeoutError::Timeout) => server.starting(started)?,
            Err(RecvTimeoutError::Disconnected) => return Err("Codex's app-server stopped as it started".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_loopback_port_is_taken_from_the_server_s_line() {
        assert_eq!(
            listening("  listening on: ws://127.0.0.1:54093\r"),
            Some("ws://127.0.0.1:54093".into())
        );
        for line in [
            "codex app-server (WebSockets)",
            "  readyz: http://127.0.0.1:54093/readyz",
            "  listening on: ws://0.0.0.0:54093",
            "  listening on: ws://127.0.0.1:",
            "  listening on: ws://127.0.0.1:54093/x",
        ] {
            assert_eq!(listening(line), None, "{line}");
        }
    }
}
