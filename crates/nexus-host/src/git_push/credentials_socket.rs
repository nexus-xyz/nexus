use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{UnixListener, UnixStream};
use tokio::task::JoinHandle;

use crate::cloud_history::{HistorySecrets, MIN_SECRET_CHARS};
use crate::files::Paths;

const TIMEOUT: Duration = Duration::from_secs(2);
const MAX_TOKEN_BYTES: u64 = 16 * 1024;

fn socket(paths: &Paths) -> PathBuf {
    paths.run().join("git.sock")
}

pub(crate) struct CredentialRecorder {
    socket: PathBuf,
    task: JoinHandle<()>,
}

impl CredentialRecorder {
    /// The host holds its lock and has made the run directory private before binding.
    pub(crate) fn start(paths: &Paths, secrets: HistorySecrets) -> io::Result<Self> {
        let socket = socket(paths);
        match std::fs::remove_file(&socket) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = UnixListener::bind(&socket)?;
        if let Err(error) = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)) {
            let _ = std::fs::remove_file(&socket);
            return Err(error);
        }
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let _ = tokio::time::timeout(TIMEOUT, learn(stream, &secrets)).await;
            }
        });
        Ok(Self { socket, task })
    }
}

impl Drop for CredentialRecorder {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.socket);
    }
}

async fn learn(mut stream: UnixStream, secrets: &HistorySecrets) -> io::Result<()> {
    let mut token = String::new();
    (&mut stream)
        .take(MAX_TOKEN_BYTES + 1)
        .read_to_string(&mut token)
        .await?;
    if token.len() as u64 <= MAX_TOKEN_BYTES
        && token.chars().take(MIN_SECRET_CHARS).count() == MIN_SECRET_CHARS
        && super::usable(&token)
    {
        secrets.remember([token.as_str()]);
        stream.write_all(&[1]).await?;
    }
    Ok(())
}

/// Git must receive the token only after the serving host confirms it learned the value.
pub(super) async fn record(paths: &Paths, token: &str) -> io::Result<()> {
    tokio::time::timeout(TIMEOUT, async {
        let mut stream = UnixStream::connect(socket(paths)).await?;
        stream.write_all(token.as_bytes()).await?;
        stream.shutdown().await?;
        if stream.read_u8().await? == 1 {
            Ok(())
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    })
    .await?
}
