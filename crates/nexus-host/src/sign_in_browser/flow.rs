//! The host's side of the shim's socket: who asked, Nexus's gate, the app's tab, and the callback.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nexus_protocol::hello::Feature;
use nexus_protocol::session::UiRequest;
use nexus_workbench::browser_routing::sign_in::{
    self, CALLBACK, CALLBACK_WAIT, Caller, Caught, Finished, Leads, Link, OPEN, OPEN_WAIT, Open, RESULT, caller,
};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, JoinSet};

use super::{Answer, replay, socket};
use crate::files::Paths;
use crate::server::Server;
use crate::v2::ui::Unanswered;

/// How long the shim has to send its line.
const READ_WAIT: Duration = Duration::from_secs(2);
/// The longest line the shim sends: a link and its field.
const MAX_LINE: u64 = sign_in::link::MAX_LINK as u64 + 64;
/// How many shims the host serves at once.
const MAX_CONNECTIONS: usize = 8;
/// How many sign-ins wait for their callback at once.
const MAX_WAITING: usize = 4;
/// How long the app may take to show how the callback went.
const RESULT_WAIT: Duration = Duration::from_secs(30);
const NO_APP: &str = "No Nexus app that opens pages for this machine is connected. Open Nexus Desktop and try again.";

/// The socket's listener, while the host runs.
pub(crate) struct Opener {
    socket: PathBuf,
    task: JoinHandle<()>,
}

impl Opener {
    /// Listens on `run/browser.sock`. The host holds its lock and has made the run directory private before binding.
    pub(crate) fn start(paths: &Paths, server: Arc<Server>) -> io::Result<Self> {
        use std::os::unix::fs::PermissionsExt as _;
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
        let task = nexus_task::spawn(async move {
            let capacity = Arc::new(Semaphore::new(MAX_CONNECTIONS));
            let waiting = Arc::new(Semaphore::new(MAX_WAITING));
            let mut connections = JoinSet::new();
            while let Ok(permit) = capacity.clone().acquire_owned().await {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                while connections.try_join_next().is_some() {}
                let (server, waiting) = (server.clone(), waiting.clone());
                connections.spawn(async move {
                    if let Err(error) = serve(stream, &server, waiting, permit).await {
                        eprintln!("nexus-host: a request to open a page: {error}");
                    }
                });
            }
        });
        Ok(Self { socket, task })
    }
}

impl Drop for Opener {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// One shim's request: it gets its answer once the tab shows, and the callback goes on without it.
async fn serve(
    stream: UnixStream,
    server: &Server,
    waiting: Arc<Semaphore>,
    connection: OwnedSemaphorePermit,
) -> io::Result<()> {
    let pid = stream.peer_cred()?.pid().and_then(|pid| u32::try_from(pid).ok());
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    let mut reader = BufReader::new(read.take(MAX_LINE));
    tokio::time::timeout(READ_WAIT, reader.read_line(&mut line))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    let opened = match serde_json::from_str::<Value>(&line) {
        Ok(asked) => match asked["url"].as_str() {
            Some(url) => open(server, pid, url, &waiting).await,
            None => Err("Say which link to open.".to_owned()),
        },
        Err(_) => Err("Say which link to open.".to_owned()),
    };
    let answer = match &opened {
        Ok(_) => Answer {
            opened: true,
            message: None,
        },
        Err(why) => Answer {
            opened: false,
            message: Some(why.clone()),
        },
    };
    let mut text = serde_json::to_string(&answer).map_err(io::Error::other)?;
    text.push('\n');
    write.write_all(text.as_bytes()).await?;
    write.shutdown().await?;
    drop(connection);
    if let Ok(Some(waits)) = opened {
        relay(server, waits).await;
    }
    Ok(())
}

/// A sign-in that waits for its callback.
pub(crate) struct Waits {
    id: String,
    thread: String,
    callback: sign_in::Callback,
    _permit: OwnedSemaphorePermit,
}

/// Opens `url` for the command that process `pid` belongs to: Ok once the tab shows, with the callback it waits for.
async fn open(server: &Server, pid: Option<u32>, url: &str, waiting: &Arc<Semaphore>) -> Result<Option<Waits>, String> {
    let link = Link::parse(url)?;
    let pid = pid.ok_or("Nexus could not tell which command asked.")?;
    let found = nexus_task::spawn_blocking(move || {
        let chain = caller::chain_of(pid);
        // The shim runs in place of `nexus-host open-url`: its parent is the command.
        let program = chain.get(1).and_then(|parent| caller::program_of(parent.pid));
        (chain, caller::said_by(pid), program)
    })
    .await;
    let (chain, said, program) = found.map_err(|error| error.to_string())?;
    let caller = caller::resolve(&chain, |leader| leads(server, leader), said.as_deref());
    open_for(server, &caller, program.as_deref(), &link, waiting).await
}

/// Opens `link` for `caller`, after Nexus's gate: Ok once the tab shows, with the callback it waits for.
pub(crate) async fn open_for(
    server: &Server,
    caller: &Caller,
    program: Option<&str>,
    link: &Link,
    waiting: &Arc<Semaphore>,
) -> Result<Option<Waits>, String> {
    if !server.hub.v2.offers(&Feature::SignIn) {
        return Err(NO_APP.into());
    }
    let thread = server.api.workbench().sign_in_gate(caller, link, program).await?;
    let permit = match link.callback {
        Some(_) => Some(
            waiting
                .clone()
                .try_acquire_owned()
                .map_err(|_| "Too many sign-ins wait for their page. Finish one first.".to_owned())?,
        ),
        None => None,
    };
    let id = format!("si_{}", uuid::Uuid::now_v7().simple());
    let args = Open {
        id: id.clone(),
        url: link.url.clone(),
        site: link.site.to_string(),
        callback: link.callback.clone(),
    };
    ask(server, &thread, OPEN, &args, OPEN_WAIT).await?;
    Ok(link.callback.clone().zip(permit).map(|(callback, permit)| Waits {
        id,
        thread,
        callback,
        _permit: permit,
    }))
}

/// What leads the Linux session `leader`: a command of a session's terminal, or the person's own shell of a session.
fn leads(server: &Server, leader: u32) -> Option<Leads> {
    if let Some(leads) = server.api.workbench().sign_in_leads(leader) {
        return Some(leads);
    }
    let thread = server.shells.as_ref()?.session_led_by(leader)?;
    Some(Leads { thread, person: true })
}

/// Waits for the tab's request to the callback, sends it to the command, and tells the app how it went.
pub(crate) async fn relay(server: &Server, waits: Waits) {
    let caught = match ask(server, &waits.thread, CALLBACK, &json!({"id": waits.id}), CALLBACK_WAIT).await {
        Ok(caught) => caught,
        // The person closed the tab, or the app left: the command keeps waiting, as it would for a browser.
        Err(_) => return,
    };
    let reached = match serde_json::from_value::<Caught>(caught) {
        Ok(caught) => replay::send(&waits.callback, &caught).await,
        Err(error) => Err(format!("The app's answer is not a request: {error}")),
    };
    let finished = match reached {
        Ok(reached) => Finished {
            id: waits.id,
            status: Some(reached.status),
            location: reached.location,
            error: None,
        },
        Err(why) => Finished {
            id: waits.id,
            status: None,
            location: None,
            error: Some(why),
        },
    };
    if let Err(why) = ask(server, &waits.thread, RESULT, &finished, RESULT_WAIT).await {
        eprintln!("nexus-host: tell the app how a sign-in went: {why}");
    }
}

/// Asks an app that offers `signIn` to do `command` for session `thread`.
async fn ask(
    server: &Server,
    thread: &str,
    command: &str,
    args: &impl Serialize,
    wait: Duration,
) -> Result<Value, String> {
    let request = UiRequest {
        id: format!("ui_{}", uuid::Uuid::now_v7().simple()),
        session: Some(thread.to_owned()),
        feature: Feature::SignIn,
        command: command.to_owned(),
        args: serde_json::to_value(args).map_err(|error| error.to_string())?,
    };
    server.hub.v2.ask_app(request, wait).await.map_err(|why| match why {
        Unanswered::Failed(why) | Unanswered::Refused(why) => why,
        Unanswered::Denied => "The person closed the page.".to_owned(),
        Unanswered::Unavailable => NO_APP.to_owned(),
        Unanswered::Ended => "The Nexus app stopped before it answered.".to_owned(),
    })
}
