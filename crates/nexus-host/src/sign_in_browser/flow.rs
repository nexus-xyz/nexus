//! The host's side of the shim's socket: who asked, Nexus's gate, the session's prompt for the app, and the callback.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use nexus_protocol::hello::Feature;
use nexus_protocol::session::UiRequest;
use nexus_workbench::browser_routing::sign_in::{
    self, CALLBACK_WAIT, Caller, Leads, Link, OPEN, OPEN_WAIT, Open, Opened, caller,
};
use nexus_workbench::event::Decision;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, JoinSet};

use super::left::{Left, Prompt};
use super::{Answer, replay, socket};
use crate::files::Paths;
use crate::server::Server;
use crate::v2::ui::Unanswered;

/// How long the shim has to send its line.
const READ_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
/// The longest line the shim sends: a link and its field.
const MAX_LINE: u64 = sign_in::link::MAX_LINK as u64 + 64;
/// How many shims the host serves at once.
const MAX_CONNECTIONS: usize = 8;
/// How many pages wait for the app at once.
const MAX_WAITING: usize = 4;

/// What the open pages share.
pub(crate) struct Pages {
    waiting: Arc<Semaphore>,
    left: Left,
}

impl Pages {
    /// The pages of this run, noted in folder `run`. It closes the prompts that an earlier run left open.
    pub(crate) fn start(run: &std::path::Path, server: &Server) -> Self {
        let (left, earlier) = Left::load(run.join("sign-in-pages.json"));
        let workbench = server.api.workbench();
        for (thread, id) in earlier {
            if let Err(error) = sign_in::close_prompt(workbench, &thread, &id, Decision::Expired) {
                eprintln!("nexus-host: close a page's prompt that a stop left open: {error}");
            }
        }
        if let Err(error) = left.forget() {
            eprintln!("nexus-host: note the open pages: {error}");
        }
        Self {
            waiting: Arc::new(Semaphore::new(MAX_WAITING)),
            left,
        }
    }
}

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
        let pages = Arc::new(Pages::start(&paths.run(), &server));
        let task = nexus_task::spawn(async move {
            let capacity = Arc::new(Semaphore::new(MAX_CONNECTIONS));
            let mut connections = JoinSet::new();
            while let Ok(permit) = capacity.clone().acquire_owned().await {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                while connections.try_join_next().is_some() {}
                let (server, pages) = (server.clone(), pages.clone());
                connections.spawn(async move {
                    if let Err(error) = serve(stream, &server, &pages, permit).await {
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

/// One shim's request: it gets its answer once the prompt is open, as a browser's opener returns at once. The page and
/// its callback go on without it.
async fn serve(stream: UnixStream, server: &Server, pages: &Pages, connection: OwnedSemaphorePermit) -> io::Result<()> {
    let pid = stream.peer_cred()?.pid().and_then(|pid| u32::try_from(pid).ok());
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    let mut reader = BufReader::new(read.take(MAX_LINE));
    tokio::time::timeout(READ_WAIT, reader.read_line(&mut line))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    let opened = match serde_json::from_str::<Value>(&line) {
        Ok(asked) => match asked["url"].as_str() {
            Some(url) => open(server, pid, url, pages).await,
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
    if let Ok(waits) = opened {
        finish(server, pages, waits).await;
    }
    Ok(())
}

/// A page whose prompt is open.
pub(crate) struct Waits {
    request: UiRequest,
    link: Link,
    _permit: OwnedSemaphorePermit,
}

impl Waits {
    fn prompt(&self) -> Prompt {
        let thread = self.request.session.clone().unwrap_or_default();
        (thread, self.request.id.clone())
    }
}

/// Opens `url` for the command that process `pid` belongs to: Ok once its prompt is open.
async fn open(server: &Server, pid: Option<u32>, url: &str, pages: &Pages) -> Result<Waits, String> {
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
    open_for(server, &caller, program.as_deref(), link, pages).await
}

/// Opens `link` for `caller`, after Nexus's gate: Ok once its prompt is open.
pub(crate) async fn open_for(
    server: &Server,
    caller: &Caller,
    program: Option<&str>,
    link: Link,
    pages: &Pages,
) -> Result<Waits, String> {
    let workbench = server.api.workbench();
    let thread = sign_in::admit(workbench, caller, &link, program).await?;
    let permit = pages
        .waiting
        .clone()
        .try_acquire_owned()
        .map_err(|_| "Too many pages wait for the person. Finish one first.".to_owned())?;
    let args = Open {
        url: link.url.clone(),
        site: link.site.to_string(),
        callback: link.callback.clone(),
    };
    let id = format!("si_{}", uuid::Uuid::now_v7().simple());
    let who = program.map_or_else(|| "A command".to_owned(), |program| format!("`{program}`"));
    let summary = format!("{who} opened a page on {} in this session's browser.", link.site);
    let prompt = (thread.clone(), id.clone());
    pages.left.add(prompt.clone()).map_err(|error| error.to_string())?;
    if let Err(error) = sign_in::open_prompt(workbench, &thread, &id, &args, summary) {
        let _ = pages.left.remove(&prompt);
        return Err(error);
    }
    let request = UiRequest {
        id,
        session: Some(thread),
        feature: Feature::SignIn,
        command: OPEN.to_owned(),
        args: serde_json::to_value(&args).map_err(|error| error.to_string())?,
    };
    Ok(Waits {
        request,
        link,
        _permit: permit,
    })
}

/// What leads the Linux session `leader`: a command of a session's terminal, or the person's own shell of a session.
fn leads(server: &Server, leader: u32) -> Option<Leads> {
    if let Some(leads) = sign_in::leads(server.api.workbench(), leader) {
        return Some(leads);
    }
    let thread = server.shells.as_ref()?.session_led_by(leader)?;
    Some(Leads { thread, person: true })
}

/// Waits for the app's answer, sends a caught callback to the command, and closes the prompt.
pub(crate) async fn finish(server: &Server, pages: &Pages, waits: Waits) {
    let wait = match waits.link.callback {
        Some(_) => CALLBACK_WAIT,
        None => OPEN_WAIT,
    };
    let prompt = waits.prompt();
    let answered = server.hub.v2.wait_for_app(waits.request.clone(), wait).await;
    let decision = match answered {
        Ok(answer) => match (serde_json::from_value::<Opened>(answer), &waits.link.callback) {
            (Ok(Opened { caught: Some(caught) }), Some(callback)) => match replay::send(callback, &caught).await {
                Ok(_) => Decision::Allow,
                Err(why) => {
                    eprintln!("nexus-host: send a page's callback to its command: {why}");
                    Decision::Deny
                }
            },
            (Ok(Opened { caught: None }), None) => Decision::Allow,
            _ => {
                eprintln!("nexus-host: the app's answer to a page does not fit its link");
                Decision::Deny
            }
        },
        // The person closed the tab or said no: the command keeps waiting, as it would for a browser.
        Err(Unanswered::Failed(_) | Unanswered::Denied | Unanswered::Refused(_)) => Decision::Deny,
        Err(Unanswered::Unavailable | Unanswered::Ended) => Decision::Expired,
    };
    let (thread, id) = &prompt;
    if let Err(error) = sign_in::close_prompt(server.api.workbench(), thread, id, decision) {
        eprintln!("nexus-host: close a page's prompt: {error}");
    }
    if let Err(error) = pages.left.remove(&prompt) {
        eprintln!("nexus-host: note the open pages: {error}");
    }
}
