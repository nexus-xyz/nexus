//! One link host per computer on this machine. The host takes an exclusive lock (`host.lock`) in the computer's link
//! folder; the first process that gets it holds the Gateway host connection and the direct listener. Other runs of the
//! same computer (each `nexus claude` or `nexus codex` run) attach to the host over a private socket (`host.sock` in the
//! same 0700 folder, and only the same user's processes are served). A run names the threads it owns; the host hands it
//! the messages for those threads, and passes its answers back to the phone.
//!
//! The socket speaks JSON lines. A run sends `{"type":"attach","threads":[…]}` (again whenever its threads change) and
//! `{"type":"send","peer":<n>,"message":{…}}`. The host sends `{"type":"deliver","peer":<n>,"device":"…","message":{…}}`
//! and `{"type":"gone","peer":<n>}` when that phone's link ends.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
#[cfg(unix)]
use tokio::sync::watch;

use crate::message::Message;

/// The lock's file in the link folder.
pub const LOCK_FILE: &str = "host.lock";
/// The socket's file in the link folder.
pub const SOCKET_FILE: &str = "host.sock";
/// The longest line on the socket: a whole link message and its envelope.
const MAX_LINE: u64 = crate::frame::MAX_OBJECT as u64 + 4096;

fn private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::symlink_metadata(dir)?.is_dir() {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

/// The exclusive lock of the link host. Held while it lives; the system lets it go if the process dies.
pub struct Lock {
    _file: File,
    dir: PathBuf,
}

impl Lock {
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// Takes the link host's lock in `dir`. None when another process holds it.
pub fn try_lock(dir: &Path) -> io::Result<Option<Lock>> {
    private_dir(dir)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Lock {
            _file: file,
            dir: dir.to_path_buf(),
        })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Whether a link host holds the lock in `dir` now. The probe takes a shared lock for an instant.
pub fn held(dir: &Path) -> bool {
    let Ok(file) = File::open(dir.join(LOCK_FILE)) else {
        return false;
    };
    match file.try_lock_shared() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Line {
    Attach {
        threads: Vec<String>,
    },
    Send {
        peer: u64,
        message: Message,
    },
    Deliver {
        peer: u64,
        device: String,
        message: Message,
    },
    Gone {
        peer: u64,
    },
    /// The OS is about to sleep (LINK.md, Reliability): the host says `bye{computer_sleeping}` to its phones.
    Sleep,
}

/// A message for an attached run's thread, from the phone on link `peer`.
#[derive(Debug, Clone, PartialEq)]
pub struct Delivery {
    pub peer: u64,
    pub device: String,
    pub message: Message,
}

struct Run {
    threads: HashSet<String>,
    lines: mpsc::Sender<Line>,
}

/// The host's side: the attached runs and their threads.
#[derive(Default)]
pub struct Hub {
    runs: Mutex<HashMap<u64, Run>>,
    next: Mutex<u64>,
    sleep: tokio::sync::Notify,
}

impl Hub {
    fn runs(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Run>> {
        self.runs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether an attached run owns `thread`.
    pub fn owns(&self, thread: &str) -> bool {
        self.runs().values().any(|run| run.threads.contains(thread))
    }

    /// The threads the attached runs own.
    pub fn threads(&self) -> Vec<String> {
        self.runs()
            .values()
            .flat_map(|run| run.threads.iter().cloned())
            .collect()
    }

    /// Hands `message` for `thread` to the run that owns it. False when none does, or it is gone.
    pub fn forward(&self, thread: &str, peer: u64, device: &str, message: Message) -> bool {
        let lines = self
            .runs()
            .values()
            .find(|run| run.threads.contains(thread))
            .map(|run| run.lines.clone());
        lines.is_some_and(|lines| {
            lines
                .try_send(Line::Deliver {
                    peer,
                    device: device.to_string(),
                    message,
                })
                .is_ok()
        })
    }

    /// Waits for a will-sleep notice ([`will_sleep`]).
    pub async fn sleep_noticed(&self) {
        self.sleep.notified().await;
    }

    /// Tells every run that the phone on link `peer` is gone.
    pub fn gone(&self, peer: u64) {
        for run in self.runs().values() {
            let _ = run.lines.try_send(Line::Gone { peer });
        }
    }

    /// Serves the socket in `dir` until `stop`. A run's `send` goes to `reply(peer, message)`.
    #[cfg(unix)]
    pub async fn serve(
        self: Arc<Self>,
        dir: &Path,
        reply: Arc<dyn Fn(u64, Message) + Send + Sync>,
        stop: watch::Receiver<bool>,
    ) -> io::Result<()> {
        private_dir(dir)?;
        let path = dir.join(SOCKET_FILE);
        // The lock is held, so a socket file left here is a dead host's.
        let _ = std::fs::remove_file(&path);
        let listener = tokio::net::UnixListener::bind(&path)?;
        let me = nix::unistd::getuid().as_raw();
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                () = crate::stopped(&stop) => break,
            };
            let Ok((stream, _)) = accepted else { continue };
            if !stream.peer_cred().is_ok_and(|cred| cred.uid() == me) {
                continue;
            }
            let id = {
                let mut next = self.next.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                *next += 1;
                *next
            };
            tokio::spawn(self.clone().run(id, stream, reply.clone()));
        }
        let _ = std::fs::remove_file(&path);
        Ok(())
    }

    #[cfg(unix)]
    async fn run(
        self: Arc<Self>,
        id: u64,
        stream: tokio::net::UnixStream,
        reply: Arc<dyn Fn(u64, Message) + Send + Sync>,
    ) {
        use tokio::io::AsyncWriteExt;
        let (read, mut write) = stream.into_split();
        let (lines, mut queue) = mpsc::channel::<Line>(256);
        self.runs().insert(
            id,
            Run {
                threads: HashSet::new(),
                lines,
            },
        );
        let writer = tokio::spawn(async move {
            while let Some(line) = queue.recv().await {
                let Ok(mut bytes) = serde_json::to_vec(&line) else {
                    continue;
                };
                bytes.push(b'\n');
                if write.write_all(&bytes).await.is_err() {
                    break;
                }
            }
        });
        let mut reader = tokio::io::BufReader::new(read);
        while let Some(line) = read_line(&mut reader).await {
            match line {
                Line::Attach { threads } => {
                    if let Some(run) = self.runs().get_mut(&id) {
                        run.threads = threads.into_iter().take(1024).collect();
                    }
                }
                Line::Send { peer, message } => reply(peer, message),
                Line::Sleep => self.sleep.notify_waiters(),
                Line::Deliver { .. } | Line::Gone { .. } => {}
            }
        }
        self.runs().remove(&id);
        writer.abort();
    }
}

#[cfg(unix)]
async fn read_line<R: tokio::io::AsyncBufRead + Unpin>(reader: &mut R) -> Option<Line> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};
    loop {
        let mut buffer = Vec::new();
        let read = (&mut *reader)
            .take(MAX_LINE)
            .read_until(b'\n', &mut buffer)
            .await
            .ok()?;
        if read == 0 || buffer.last() != Some(&b'\n') {
            return None;
        }
        if let Ok(line) = serde_json::from_slice(&buffer) {
            return Some(line);
        }
    }
}

/// Tells the link host in `dir` that the OS is about to sleep, and waits until it took the notice. Fails when no host
/// serves there.
#[cfg(unix)]
pub async fn will_sleep(dir: &Path) -> io::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::UnixStream::connect(dir.join(SOCKET_FILE)).await?;
    let mut bytes = serde_json::to_vec(&Line::Sleep).map_err(io::Error::other)?;
    bytes.push(b'\n');
    stream.write_all(&bytes).await?;
    stream.shutdown().await?;
    // The host checks who connected when it accepts, so the socket stays open until it has read the line and closed.
    let mut rest = [0u8; 64];
    while stream.read(&mut rest).await? > 0 {}
    Ok(())
}

/// A run's side: what the host hands it, and a way to answer.
pub struct Attachment {
    pub deliveries: mpsc::Receiver<Delivery>,
    /// Links that ended: their peers get nothing more.
    pub gone: mpsc::Receiver<u64>,
    lines: mpsc::Sender<Line>,
}

/// Sends a run's answers to the host, from any task.
#[derive(Clone)]
pub struct Replier(mpsc::Sender<Line>);

impl Replier {
    /// Sends `message` to the phone on link `peer`.
    pub fn send(&self, peer: u64, message: Message) -> bool {
        self.0.try_send(Line::Send { peer, message }).is_ok()
    }
}

impl Attachment {
    /// Sends `message` to the phone on link `peer`.
    pub fn send(&self, peer: u64, message: Message) -> bool {
        self.lines.try_send(Line::Send { peer, message }).is_ok()
    }

    pub fn replier(&self) -> Replier {
        Replier(self.lines.clone())
    }

    /// Names the threads this run owns now.
    pub fn threads(&self, threads: Vec<String>) -> bool {
        self.lines.try_send(Line::Attach { threads }).is_ok()
    }
}

/// Attaches to the link host in `dir`, owning `threads`. Fails when no host serves there. The attachment ends (its
/// receivers close) when the host goes.
#[cfg(unix)]
pub async fn attach(dir: &Path, threads: Vec<String>) -> io::Result<Attachment> {
    use tokio::io::AsyncWriteExt;
    let stream = tokio::net::UnixStream::connect(dir.join(SOCKET_FILE)).await?;
    let (read, mut write) = stream.into_split();
    let (lines, mut queue) = mpsc::channel::<Line>(256);
    let (delivered, deliveries) = mpsc::channel(256);
    let (ended, gone) = mpsc::channel(64);
    lines
        .try_send(Line::Attach { threads })
        .map_err(|_| io::Error::other("link: the attachment closed"))?;
    tokio::spawn(async move {
        while let Some(line) = queue.recv().await {
            let Ok(mut bytes) = serde_json::to_vec(&line) else {
                continue;
            };
            bytes.push(b'\n');
            if write.write_all(&bytes).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let mut reader = tokio::io::BufReader::new(read);
        while let Some(line) = read_line(&mut reader).await {
            match line {
                Line::Deliver { peer, device, message } => {
                    if delivered.send(Delivery { peer, device, message }).await.is_err() {
                        break;
                    }
                }
                Line::Gone { peer } => {
                    let _ = ended.try_send(peer);
                }
                Line::Attach { .. } | Line::Send { .. } | Line::Sleep => {}
            }
        }
    });
    Ok(Attachment {
        deliveries,
        gone,
        lines,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        // Short: a Unix socket's path is limited to about 100 bytes.
        PathBuf::from("/tmp").join(format!("nxl-{}", &uuid_like()[..8]))
    }

    fn uuid_like() -> String {
        let mut bytes = [0u8; 8];
        let _ = getrandom::fill(&mut bytes);
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn a_sleep_line_reads_back() {
        let json = serde_json::to_string(&Line::Sleep).expect("json");
        assert_eq!(json, r#"{"type":"sleep"}"#);
        assert!(matches!(serde_json::from_str::<Line>(&json), Ok(Line::Sleep)));
    }

    #[test]
    fn one_process_holds_the_lock() {
        let dir = dir();
        let first = try_lock(&dir).expect("lock").expect("first holds it");
        assert!(try_lock(&dir).expect("lock").is_none(), "a second does not");
        assert!(held(&dir));
        drop(first);
        assert!(!held(&dir));
        assert!(try_lock(&dir).expect("lock").is_some(), "free again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_run_gets_its_threads_messages_and_answers_back() {
        let dir = dir();
        let hub = Arc::new(Hub::default());
        let (stop_tx, stop) = watch::channel(false);
        let (replied, mut replies) = mpsc::unbounded_channel();
        let reply: Arc<dyn Fn(u64, Message) + Send + Sync> = Arc::new(move |peer, message| {
            let _ = replied.send((peer, message));
        });
        let serving = tokio::spawn({
            let (hub, dir) = (hub.clone(), dir.clone());
            async move { hub.serve(&dir, reply, stop).await }
        });
        let mut run = loop {
            if let Ok(run) = attach(&dir, vec!["t1".into()]).await {
                break run;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        while !hub.owns("t1") {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(!hub.owns("t2"));
        let watch = Message::Unwatch { thread_id: "t1".into() };
        assert!(hub.forward("t1", 7, "dev_phone", watch.clone()));
        assert!(!hub.forward("t2", 7, "dev_phone", watch.clone()), "no run owns t2");
        assert_eq!(
            run.deliveries.recv().await,
            Some(Delivery {
                peer: 7,
                device: "dev_phone".into(),
                message: watch
            })
        );
        assert!(run.send(7, Message::Pong { t: 1 }));
        assert_eq!(replies.recv().await, Some((7, Message::Pong { t: 1 })));
        hub.gone(7);
        assert_eq!(run.gone.recv().await, Some(7));
        let noticed = tokio::spawn({
            let hub = hub.clone();
            async move { hub.sleep_noticed().await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        will_sleep(&dir).await.expect("the host takes the notice");
        tokio::time::timeout(std::time::Duration::from_secs(5), noticed)
            .await
            .expect("the will-sleep notice reaches the host")
            .expect("task");
        let _ = stop_tx.send(true);
        let _ = serving.await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
