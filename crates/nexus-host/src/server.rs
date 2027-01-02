//! The WebSocket. One connection per client, on the private Unix socket
//! (or a loopback port), reached through `ssh -L`:
//!
//! A client whose hello names a later protocol than 1 goes to [`crate::v2`]. The rest of this page is version 1.
//!
//! 1. The client sends `{ "hello": { "token": "…", "protocol": 1 } }` first, within ten seconds. The host answers
//!    `{ "hello": { "version", "protocol", "machine", "org" } }`, or `{ "error": "…" }` and closes: a wrong token, or a
//!    protocol it does not speak (the hello still carries its own, so the app can offer "Update now").
//! 2. Then requests `{ "id", "call", "args" }` (the `wb_*` commands, [`nexus_workbench::api::COMMANDS`],
//!    `host_status` and `host_reserve`), each answered `{ "id", "ok" }` or `{ "id", "error" }`, in the order they
//!    finish. `host_reserve` (`{ "for": "update" | "sleep" }`) reserves the machine for a stop: refused with
//!    `busy: …` while work holds it ([`nexus_workbench::lease`]).
//!    On a server or a cloud machine, the `wb_shell_*` calls also open and drive the person's own shells there
//!    ([`nexus_workbench::shell_pty`]), for the person's own app only ([`Peer::is_the_person`]). `host_terminal`
//!    takes the person's actions on a session's shared terminal, for the person's own app only too.
//! 3. Pushed between them: `{ "event": "wb:event", "payload": … }` and the other `wb:*` events ([`Hub`]).
//!
//! Catching up after a disconnect is the client's: it reconnects (the host is subscribed before it answers the hello),
//! reads `wb_thread_events` after the last `seq` it has, then keeps the live events with a greater `seq`. Events are
//! stored before they are pushed, so nothing falls between the two. A client too slow for the push queue is closed
//! (it catches up the same way) rather than skipped over in silence.
//!
//! A client that stops reading (a laptop asleep with its tunnel still open) is dropped once it has taken no bytes for
//! [`WRITE_STALL`]: a write that cannot go on does not hold the connection until the network gives up on it.
//!
//! Upgrades that carry an `Origin` header are refused: a web page on the laptop cannot use the tunnel.
//!
//! On a cloud machine, the app's connections also come through Gateway ([`crate::relay`]). Gateway checked the
//! person, so a relayed hello's token is not checked ([`Peer::Relayed`]); its protocol is. `host_provision` puts the
//! app's setup on the machine ([`crate::provision`]).
//!
//! The desktop app's own service ([`crate::local`]) also takes the app's Gateway sign-in: in the hello
//! (`{ "hello": { "token", "protocol", "signIn": { "gateway", "token", "scope" } } }`), so nothing starts before it,
//! and again with `host_sign_in` when the person signs in to another organization. With no app, the service signs in
//! with what the app saved ([`crate::own_account`]). With the app's session sync on, the
//! sign-in also carries this computer's device key (`deviceKey`), so the service syncs as the app would; an app that signs
//! the service in with `signInEngine` hands the key with `host_device_key` instead. A server refuses both: it signs in
//! with its own device token. The service also says where a session's folder
//! is (`host_folder`), for the app's "Open in" on this computer. It passes its agents' calls of the app's tools to the
//! app as `host:app_call` pushes, which the app answers with `host_app_reply` ([`crate::app_relay`]).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::{SinkExt, StreamExt};
use nexus_workbench::Emit;
use nexus_workbench::api::{Answer, Api, Push, Reply, Request};
pub use nexus_workbench::api::{HostInfo, PROTOCOL};
use nexus_workbench::event::{Delta, DeltaUpdate, ThreadStatus, ThreadSummary};
use nexus_workbench::gateway_owned::Origin;
use nexus_workbench::lease::{Lease, Reserve};
use nexus_workbench::machine_awake::HeldBy;
use nexus_workbench::machine_awake::running::{self, Running};
use nexus_workbench::reply_stream::RAW_FEATURE;
use nexus_workbench::session_feed::Moved;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpListener;
#[cfg(unix)]
use tokio::net::UnixListener;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::Sleep;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request as Upgrade, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

/// The older calls' answer about a session that this host does not show while it has no sign-in. Apps show it as it is.
const SIGNED_OUT: &str =
    "Nexus is signed out on this computer, so it cannot look for this session. Sign in and try again.";
const NOT_KNOWN_YET: &str =
    "Nexus cannot tell yet whose sign-in this computer has, so it cannot look for this session. Try again soon.";

/// How long a new connection has to say hello.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a client may take no bytes at all before it is dropped. A slow link still takes some bytes in that time;
/// only a client that stopped reading takes none.
pub const WRITE_STALL: Duration = Duration::from_secs(30);

/// Pushes held per client before it counts as too slow (streamed text is most of them).
const PUSH_QUEUE: usize = 4096;

/// What the workbench shows, as JSON for every connected client.
#[derive(Clone)]
pub struct Hub {
    tx: broadcast::Sender<Arc<str>>,
    // Each client subscribes to one queue. Keep requests ordered with later run-end events.
    desktop: broadcast::Sender<Arc<str>>,
    // As `tx`, with streamed text before the "Show replies" filter in place of the filtered text.
    raw: broadcast::Sender<Arc<str>>,
    activity: Arc<Mutex<Activity>>,
    /// A turn started after an idle heartbeat ([`Hub::beat_now`]).
    beat: Arc<tokio::sync::Notify>,
    /// The clients that speak version 2 of the protocol.
    pub(crate) v2: crate::v2::ui::Clients,
    /// What those clients know of the agents of this computer.
    pub(crate) agents: crate::v2::agents::Agents,
    /// What changed, for the watches of those clients ([`Hub::moves`]).
    moves: broadcast::Sender<Moved>,
    /// How many apps are connected ([`Hub::app_joined`]).
    apps: watch::Sender<usize>,
    /// How many of the version 1 clients are Nexus Desktop ([`Hub::desktop_joined`]).
    desktops: watch::Sender<usize>,
    /// The app asked its own service to stop ([`Hub::ask_stop`]).
    stop: Arc<tokio::sync::Notify>,
    /// The commands of the app in this program that carry what the person typed.
    pub(crate) typed: crate::typed_input::TypedInputs,
    /// Which app holds each session ([`crate::session_apps`]).
    pub session_apps: crate::session_apps::SessionApps,
    /// The apps that named themselves in their hello, with how many connections each has now ([`Hub::named_app`]).
    named: Arc<Mutex<HashMap<String, usize>>>,
    /// Pushes for one named app: its id, and the push ([`Hub::push_to`]).
    targeted: broadcast::Sender<(Arc<str>, Arc<str>)>,
}

/// The pushes for one named app: each with the id of the app it is for ([`Hub::push_to`]).
pub(crate) type AppPushes = broadcast::Receiver<(Arc<str>, Arc<str>)>;

/// A connection of a named app, counted until it is dropped ([`Hub::named_app`]).
pub(crate) struct NamedApp {
    named: Arc<Mutex<HashMap<String, usize>>>,
    app: String,
}

impl Drop for NamedApp {
    fn drop(&mut self) {
        let mut named = self.named.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(count) = named.get_mut(&self.app) {
            *count -= 1;
            if *count == 0 {
                named.remove(&self.app);
            }
        }
    }
}

/// An app's connection, counted until it is dropped ([`Hub::app_joined`], [`Hub::desktop_joined`]).
pub(crate) struct AppHere(watch::Sender<usize>);

impl Drop for AppHere {
    fn drop(&mut self) {
        self.0.send_modify(|apps| *apps -= 1);
    }
}

/// Whether a session's agent is working, or waiting for the person: a turn is in progress. A turn that waits for the
/// person's answer is work, for a cloud machine's sleep too: a stop would expire the approval.
fn busy(status: ThreadStatus) -> bool {
    matches!(
        status,
        ThreadStatus::Starting | ThreadStatus::Running | ThreadStatus::Approval
    )
}

/// Whether a session's agent is working right now. A turn that waits for the person's answer (a permission prompt) is
/// left to its lease claim: on a cloud machine it holds the machine only for the person's answer wait.
fn working(status: ThreadStatus) -> bool {
    matches!(status, ThreadStatus::Starting | ThreadStatus::Running)
}

/// Whether an item that counts holds the machine past what working sessions' status shows ([`working`]): a question
/// to the person within its answer wait, a command, a watch, a sub-agent or a wake-up left past or under a turn, a
/// wait on linked sessions, the machine's setup, a job in the person's own shells, or work on its way to an agent. The
/// heartbeat's idle clock starts when that work ends, not at the turn that left it. An agent's request to stay awake
/// is left out: the heartbeat reports it on its own (`heldUntil`), as the person's hold.
fn held_past_turns(items: &[Running], turning: &HashSet<&str>) -> bool {
    items.iter().any(|item| {
        item.counted
            && item.kind != running::Kind::AgentRequest
            && !(item.turn && item.kind != running::Kind::Question && turning.contains(item.session.as_str()))
    })
}

/// The sessions whose agent is working now ([`working`]), without those whose turn holds the machine no more.
fn turning<'a>(threads: &'a [ThreadSummary], lease: &Lease) -> HashSet<&'a str> {
    threads
        .iter()
        .filter(|t| working(t.status) && !lease.let_go(&t.id))
        .map(|t| t.id.as_str())
        .collect()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// When the host last had a turn running, for `host_status`'s `idleSince`: a cloud machine's app sleeps it after it has
/// been idle for a while, and needs the host (which sees every turn) to say since when, not its own guess from the
/// times it happened to look.
///
/// Every thread update passes through the [`Hub`], so a turn ending is seen the moment its status leaves
/// working/waiting. The host's own count of busy sessions at each `host_status` is the truth and this is only the
/// memory of the moment before: if a busy session is gone from the count without an update (deleted, say), that
/// counts as its turn ending now.
///
/// A cloud machine's heartbeat ([`crate::cloud`]) also needs two more clocks: when the machine's work last ended (the
/// turns, and the rest of its lease), and when the person last used the machine (`interactedAt`: the last call that
/// is not a background read, [`nexus_remote::activity::background`]).
#[derive(Debug)]
struct Activity {
    /// Sessions seen busy and not yet seen otherwise.
    busy: HashSet<String>,
    /// Unix ms: when the host started, or when the last turn was seen to end.
    since: i64,
    /// Sessions seen busy for the heartbeat's clock, and not yet seen otherwise.
    working: HashSet<String>,
    /// Unix ms: when the host started, or when the machine's work was last seen to end.
    agent_since: i64,
    /// Work held the machine past the turns at the last heartbeat ([`Server::heartbeat`]).
    background: bool,
    /// The last heartbeat said busy. A turn that starts after an idle one sends the next at once ([`Hub::beat_now`]).
    reported_busy: bool,
    /// Unix ms: the last call from a client that was the person using the machine. None until the first one.
    interacted: Option<i64>,
    /// Unix ms: since when work has held the machine without a break, as the heartbeats saw it. None while nothing
    /// holds it. The machine limit counts from it, or from the person's last call if that is later
    /// ([`nexus_workbench::machine_awake::running::past_machine_limit`]).
    held_since: Option<i64>,
}

/// Since when, given the sessions remembered as active and how many are active right now: None while any is.
fn quiet_since(seen: &mut HashSet<String>, since: &mut i64, active: usize, now: i64) -> Option<i64> {
    if active > 0 {
        return None;
    }
    // Sessions we saw active that are not any more, with no update that said so.
    if !seen.is_empty() {
        seen.clear();
        *since = now;
    }
    Some(*since)
}

impl Activity {
    fn new(now: i64) -> Activity {
        Activity {
            busy: HashSet::new(),
            since: now,
            working: HashSet::new(),
            agent_since: now,
            background: false,
            reported_busy: false,
            interacted: None,
            held_since: None,
        }
    }

    /// A heartbeat saw work hold the machine (`held`) or none. Answers since when it has held it without a break.
    fn held(&mut self, held: bool, now: i64) -> Option<i64> {
        self.held_since = held.then(|| self.held_since.unwrap_or(now));
        self.held_since
    }

    /// A thread update: its session is busy or it is not. True when a turn starts while the last heartbeat said idle:
    /// Gateway must hear it before it puts the machine to sleep.
    fn seen(&mut self, thread: &str, status: ThreadStatus, now: i64) -> bool {
        if busy(status) {
            self.busy.insert(thread.to_string());
            self.working.insert(thread.to_string());
            return !self.reported_busy;
        }
        let ended = self.busy.remove(thread);
        if ended {
            self.since = now;
        }
        // A heartbeat while the turn waited for the person forgot it as work, and a short turn can end after the
        // answer with no update that it ran again: its end is still when the work ended.
        if self.working.remove(thread) || ended {
            self.agent_since = now;
        }
        false
    }

    /// `idleSince` given how many sessions are busy right now: None while any is.
    fn idle_since(&mut self, running: usize, now: i64) -> Option<i64> {
        quiet_since(&mut self.busy, &mut self.since, running, now)
    }

    /// `agentIdleSince` given how many agents are working right now and whether the lease holds more work: None while
    /// either does. When that work ends, the idle time starts then, not at the turn that left it running.
    fn agent_idle_since(&mut self, working: usize, background: bool, now: i64) -> Option<i64> {
        if background {
            self.background = true;
            return None;
        }
        if std::mem::take(&mut self.background) {
            self.agent_since = now;
        }
        quiet_since(&mut self.working, &mut self.agent_since, working, now)
    }
}

/// What a cloud machine's heartbeat says about its sessions ([`crate::cloud`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Heartbeat {
    /// An agent is working now, or the machine's lease holds other work ([`nexus_workbench::lease`]): work left past
    /// a turn, the machine's setup, a job in the person's shells. A turn waiting for the person's answer counts for
    /// the person's answer wait ([`nexus_workbench::machine_awake::Settings::answer_wait`]), then as idle.
    pub busy: bool,
    /// Unix ms: when the machine's work last ended. None while it is busy.
    pub agent_idle_since: Option<i64>,
    /// Unix ms: the person's last call. None if there was none since the host started.
    pub interacted_at: Option<i64>,
    /// Unix ms: when the machine's next scheduled run is due, or its next session continues at its limit's reset. None
    /// when neither waits for a time.
    pub next_run_at: Option<i64>,
    /// Unix ms: until when the person or an agent asked to keep the machine awake. None when nothing holds it. An
    /// agent's request that does not count (its switch is off, or the machine limit) is left out.
    pub held_until: Option<i64>,
    /// What holds the machine now, item by item, and what would but does not count
    /// ([`nexus_workbench::machine_awake::running`]).
    pub running: Vec<Running>,
}

/// What holds the machine now, as the heartbeat and `host_keep_awake` read it.
struct Judged {
    items: Vec<Running>,
    held_until: Option<i64>,
}

impl Default for Hub {
    fn default() -> Hub {
        Hub::new()
    }
}

impl Hub {
    pub fn new() -> Hub {
        Hub {
            tx: broadcast::channel(PUSH_QUEUE).0,
            desktop: broadcast::channel(PUSH_QUEUE).0,
            raw: broadcast::channel(PUSH_QUEUE).0,
            activity: Arc::new(Mutex::new(Activity::new(now_ms()))),
            beat: Arc::new(tokio::sync::Notify::new()),
            v2: crate::v2::ui::Clients::default(),
            agents: crate::v2::agents::Agents::default(),
            moves: broadcast::channel(PUSH_QUEUE).0,
            apps: watch::Sender::new(0),
            desktops: watch::Sender::new(0),
            stop: Arc::new(tokio::sync::Notify::new()),
            typed: crate::typed_input::TypedInputs::default(),
            session_apps: crate::session_apps::SessionApps::default(),
            named: Arc::default(),
            targeted: broadcast::channel(PUSH_QUEUE).0,
        }
    }

    /// A connection of app `app`, which named itself in its hello. It gets the pushes for that app until the returned
    /// guard is dropped.
    pub(crate) fn named_app(&self, app: &str) -> (NamedApp, AppPushes) {
        let pushes = self.targeted.subscribe();
        let mut named = self.named.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *named.entry(app.to_string()).or_default() += 1;
        let guard = NamedApp {
            named: self.named.clone(),
            app: app.to_string(),
        };
        (guard, pushes)
    }

    /// Whether app `app` is connected now.
    pub(crate) fn has_app(&self, app: &str) -> bool {
        let named = self.named.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        named.contains_key(app)
    }

    /// Sends the host's own event `event` to the connections of app `app` only; with none, it is dropped.
    pub(crate) fn push_to(&self, app: &str, event: &str, payload: &Value) {
        let push = json!({ "event": event, "payload": payload }).to_string();
        let _ = self.targeted.send((app.into(), push.into()));
    }

    /// Tells every version 2 watch. With none, it is dropped.
    pub(crate) fn moved(&self, moved: Moved) {
        let _ = self.moves.send(moved);
    }

    pub(crate) fn moves(&self) -> broadcast::Receiver<Moved> {
        self.moves.subscribe()
    }

    /// An app connected to its own service: a client whose hello says how the person is signed in. The `nexus` CLI
    /// says nothing of it and is not one. An app watches pull requests and shows the browser itself, so the service
    /// does neither meanwhile ([`crate::alone`]).
    pub(crate) fn app_joined(&self) -> AppHere {
        self.apps.send_modify(|apps| *apps += 1);
        AppHere(self.apps.clone())
    }

    /// How many apps are connected, now and as they come and go.
    pub(crate) fn apps(&self) -> watch::Receiver<usize> {
        self.apps.subscribe()
    }

    pub(crate) fn app_here(&self) -> bool {
        *self.apps.borrow() > 0
    }

    /// Nexus Desktop connected, to any host. It answers an agent's note writes. A phone and Gateway's own stream connect
    /// as clients too, and answer none.
    pub(crate) fn desktop_joined(&self) -> AppHere {
        self.desktops.send_modify(|desktops| *desktops += 1);
        AppHere(self.desktops.clone())
    }

    pub(crate) fn desktop_here(&self) -> bool {
        *self.desktops.borrow() > 0
    }

    /// The app asked its own service to stop (`host_stop`). Kept until [`Hub::stop_asked`] hears it.
    pub fn ask_stop(&self) {
        self.stop.notify_one();
    }

    /// Until the app asks its own service to stop ([`Hub::ask_stop`]).
    pub async fn stop_asked(&self) {
        self.stop.notified().await;
    }

    /// Until a turn starts while the last heartbeat said idle. Gateway sleeps an idle machine by the last report, so
    /// the cloud heartbeat sends the next one at once, not up to a minute later.
    pub async fn beat_now(&self) {
        self.beat.notified().await;
    }

    /// Sends the next heartbeat at once ([`Hub::beat_now`]): what keeps the machine awake changed, and Gateway must
    /// hear it before it decides on a sleep.
    pub fn ask_beat(&self) {
        self.beat.notify_one();
    }

    /// Sends `emit` to every client connected now; with none, it is dropped (the event log keeps what matters).
    pub fn publish(&self, emit: &Emit) {
        // Version 2 clients are not counted below.
        match emit {
            Emit::Event(event) => self.moved(Moved::Session(event.thread_id.clone())),
            Emit::Thread(thread) => self.moved(Moved::Session(thread.id.clone())),
            Emit::Projects(_) => self.moved(Moved::Projects),
            _ => {}
        }
        // Before the early return: with no client connected, turns still start and end.
        if let Emit::Thread(thread) = emit
            && let Ok(mut activity) = self.activity.lock()
            && activity.seen(&thread.id, thread.status, now_ms())
        {
            self.beat.notify_one();
        }
        if self.clients() == 0 {
            return;
        }
        let Ok(text) = serde_json::to_string(&Push::new(emit)) else {
            return;
        };
        match emit {
            // Text the filter let through. A withdrawal is for every client: raw text can show the draft too.
            Emit::Delta(delta) if !matches!(delta.update(), DeltaUpdate::Withdraw) => {
                self.broadcast_filtered(text.into())
            }
            _ => self.broadcast(text.into()),
        }
    }

    pub fn wants_raw_deltas(&self) -> bool {
        self.raw.receiver_count() > 0
    }

    /// Sends streamed text before the filter to the clients that asked for it.
    pub fn publish_raw_delta(&self, delta: Delta) {
        if let Ok(text) = serde_json::to_string(&Push::new(&Emit::Delta(delta))) {
            let _ = self.raw.send(text.into());
        }
    }

    /// The person used the machine now: a client call that is not a background read.
    pub fn interacted(&self, now: i64) {
        if let Ok(mut activity) = self.activity.lock() {
            activity.interacted = Some(now);
        }
    }

    /// When the person last used the machine (unix ms).
    pub fn interacted_at(&self) -> Option<i64> {
        self.activity.lock().ok().and_then(|activity| activity.interacted)
    }

    /// Sends the host's own event `event` to every client connected now; with none, it is dropped.
    pub fn push(&self, event: &str, payload: &Value) {
        if self.clients() == 0 {
            return;
        }
        self.broadcast(json!({ "event": event, "payload": payload }).to_string().into());
    }

    fn broadcast(&self, push: Arc<str>) {
        let _ = self.raw.send(push.clone());
        self.broadcast_filtered(push);
    }

    fn broadcast_filtered(&self, push: Arc<str>) {
        let _ = self.tx.send(push.clone());
        let _ = self.desktop.send(push);
    }

    /// Only a local Desktop that opted into service-owned files may open the consent card.
    pub(crate) fn request_secret(&self, payload: &Value) -> bool {
        let push = json!({ "event": nexus_workbench::app_socket::CALL_EVENT, "payload": payload });
        self.desktop.send(push.to_string().into()).is_ok()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<str>> {
        self.tx.subscribe()
    }

    /// How many clients are connected now (each one is subscribed from its hello until it leaves).
    pub fn clients(&self) -> usize {
        self.tx.receiver_count() + self.desktop.receiver_count() + self.raw.receiver_count()
    }

    /// Whether a version 1 app is connected that asks the person for a secret this service keeps.
    pub(crate) fn takes_secrets(&self) -> bool {
        self.desktop.receiver_count() > 0
    }
}

#[derive(Debug, Deserialize)]
struct ClientHello {
    hello: HelloBody,
}

#[derive(Debug, Deserialize)]
struct HelloBody {
    #[serde(default, rename = "clientFeatures")]
    features: Vec<String>,
    token: String,
    protocol: u32,
    #[serde(default, rename = "signIn")]
    sign_in: Option<DesktopHello>,
    /// The app's own id ([`crate::session_apps`]). Absent: an older app, or a client that is no app.
    #[serde(default)]
    app: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DesktopHello {
    #[serde(default, rename = "clientFeatures")]
    features: Vec<String>,
    #[serde(flatten)]
    session: HelloSession,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum HelloSession {
    SignedIn(SignInBody),
    Local {
        #[serde(rename = "localMcp")]
        mcp: nexus_workbench::mcp_servers::Handed,
        accounts: Vec<nexus_workbench::accounts::Choice>,
    },
    // A distinct key makes older hosts reject this handshake instead of treating it as signed out.
    LocalAccountPending {
        #[serde(rename = "localAccountPendingMcp")]
        mcp: nexus_workbench::mcp_servers::Handed,
        accounts: Vec<nexus_workbench::accounts::Choice>,
    },
}

/// The desktop app's Gateway sign-in, for its own service.
#[derive(Debug, Clone, Deserialize)]
pub struct SignInBody {
    pub gateway: String,
    pub token: String,
    /// The sessions' scope, as the app scopes them (`<gateway>|<org>`).
    pub scope: String,
    /// This computer's device key, while the app's session sync would run: the service syncs as the app's computer
    /// ([`crate::local_sync`]). Absent: it syncs nothing.
    #[serde(default, rename = "deviceKey")]
    pub device_key: Option<String>,
    /// Settings' MCP servers and their keychain values, for the service's agents ([`crate::app_relay::AppTools`]).
    /// Absent: none. Settings' later saves come as `host_mcp_servers` (`nexus_workbench::mcp_servers::SERVICE_CALL`).
    #[serde(default)]
    pub mcp: Option<nexus_workbench::mcp_servers::Handed>,
    /// Settings' plan accounts and rotation, which the service's new sessions start on. Absent (an older app): the
    /// service keeps what it had. Settings' later saves come as `host_accounts` (`nexus_workbench::accounts::SERVICE_CALL`).
    #[serde(default)]
    pub accounts: Option<Vec<nexus_workbench::accounts::Choice>>,
    /// Settings' prefix for the branches of new worktrees. Absent (an older app): the service keeps what it had.
    /// Settings' later saves come with the worktree folders ([`WorktreeRoots`]).
    #[serde(default, rename = "branchPrefix")]
    pub branch_prefix: Option<String>,
}

/// Everything a connection needs.
pub struct Server {
    pub api: Api,
    pub hub: Hub,
    pub token: String,
    pub info: HostInfo,
    /// The desktop app's own service: the host it signs in with the app's sign-in. None on a server.
    pub local: Option<Arc<crate::gateway::HeadlessHost>>,
    /// Where `host_provision` puts a cloud machine's setup ([`crate::provision`]). None: it is refused (the app's own
    /// service).
    pub provision: Option<crate::provision::Places>,
    /// The person's own shells ([`nexus_workbench::shell_pty`]), which version 2 has as a session's terminals. The
    /// `wb_shell_*` calls of version 1 reach them on a server or a cloud machine only: on the app's own service, an app
    /// of that version runs its shells itself. None: an app that runs the workbench itself ([`crate::in_app`]).
    pub shells: Option<nexus_workbench::shell_pty::Shells>,
    /// The native sessions this server runs ([`crate::session_runner`]). None: the app's own service.
    pub runners: Option<Arc<crate::session_runner::SessionRunners>>,
    /// The host whose agents may get the app's tools: the app's own service, a person's own server or a cloud machine
    /// ([`crate::app_relay`]). It takes Settings' MCP servers and the app's answers only once it has them
    /// (`app_tools()`). None: none (tests).
    pub tools_host: Option<Arc<crate::gateway::HeadlessHost>>,
}

impl Server {
    /// The app's tools of this host's agents, when they get them.
    pub(crate) fn app_tools(&self) -> Option<Arc<crate::app_relay::AppTools>> {
        self.tools_host.as_ref().and_then(|host| host.app_tools())
    }

    /// Whether this host is a cloud machine Nexus made (`cloud.json`): not a paired server, not the app's own service.
    pub(crate) fn on_cloud(&self) -> bool {
        self.provision
            .as_ref()
            .is_some_and(|places| places.root.join(crate::files::CLOUD).exists())
    }

    /// Whether this is an app's own service that says which folder is a copy of an organization's project.
    pub(crate) fn links_projects(&self) -> bool {
        self.local.as_ref().is_some_and(|host| host.links_projects())
    }

    /// The scope whose links the projects show. None: they show none.
    pub(crate) fn cloud_scope(&self) -> Option<String> {
        let host = self.local.as_ref().filter(|host| host.links_projects())?;
        Some(host.scope())
    }
}

/// A `host_worktree_roots` call's body: the folders as Settings chose them.
#[derive(Debug, Deserialize)]
struct WorktreeRoots {
    worktrees: PathBuf,
    reviews: PathBuf,
    /// The prefix of new worktrees' branches. An older app says none.
    #[serde(default, rename = "branchPrefix")]
    branch_prefix: Option<String>,
}

impl Server {
    /// `host_stop`: the app stops its own service, as SIGTERM does on Unix (Windows has no signals). The service
    /// then stops its agents as on any stop. Only the app's own service takes it, and only from a client that passed
    /// the token.
    fn stop_service(&self, peer: Peer) -> Result<(), String> {
        if self.local.is_none() || peer != Peer::Local {
            return Err("Only the desktop app stops its own background service.".into());
        }
        self.hub.ask_stop();
        Ok(())
    }

    /// `host_worktree_roots`: only from the app whose service this is.
    fn worktree_roots(&self, args: Value) -> Result<(), String> {
        if self.local.is_none() {
            return Err("This Nexus host takes no worktree folders from an app.".into());
        }
        let roots: WorktreeRoots =
            serde_json::from_value(args).map_err(|error| format!("Not the worktree folders: {error}."))?;
        self.api
            .workbench()
            .set_worktree_roots(Some(roots.worktrees), Some(roots.reviews));
        match roots.branch_prefix {
            Some(prefix) => self.api.workbench().set_branch_prefix(&prefix),
            None => Ok(()),
        }
    }
}

impl Server {
    /// A request's answer, from a client at the other end of `peer`: the host's own calls, else the shared `wb_*`
    /// commands.
    pub async fn answer(&self, mut request: Request, peer: Peer) -> Reply {
        if peer.relayed() && self.local.as_ref().is_some_and(|host| host.session_scope().is_local()) {
            return Reply {
                id: request.id,
                answer: Answer::Error("Only the desktop app can use the signed-out service.".into()),
            };
        }
        if let Err(reason) = nexus_workbench::api::check_legacy_create(&request.call, &request.args) {
            return Reply {
                id: request.id,
                answer: Answer::Error(reason),
            };
        }
        // A bot's conversation: only Gateway's own stream changes it, through the host's own calls as through `wb_*`.
        if let Err(reason) = self
            .api
            .workbench()
            .admit_call(peer.origin(), &request.call, &request.args)
        {
            return Reply {
                id: request.id,
                answer: Answer::Error(reason),
            };
        }
        if let Some(runners) = &self.runners {
            runners.note(&request.call, &mut request.args);
        }
        if let Err(reason) = self.shows_session(&request.args).await {
            return Reply {
                id: request.id,
                answer: Answer::Error(reason),
            };
        }
        if !nexus_remote::activity::background(&request.call) {
            self.hub.interacted(now_ms());
        }
        if nexus_workbench::shell_pty::CALLS.contains(&request.call.as_str()) {
            return Reply {
                id: request.id,
                answer: match self.shell(&request.call, request.args, peer).await {
                    Ok(value) => Answer::Ok(value),
                    Err(error) => Answer::Error(error),
                },
            };
        }
        match request.call.as_str() {
            crate::mcp::REDACT_CALL if peer == Peer::Local => Reply {
                id: request.id,
                answer: match &self.tools_host {
                    Some(host) => match host.redact_mcp_body(request.args).await {
                        Ok(value) => Answer::Ok(value),
                        Err(error) => Answer::Error(error),
                    },
                    None => Answer::Error(crate::secrets::UNAVAILABLE.into()),
                },
            },
            nexus_remote::local::STOP_CALL => Reply {
                id: request.id,
                answer: match self.stop_service(peer) {
                    Ok(()) => Answer::Ok(Value::Null),
                    Err(error) => Answer::Error(error),
                },
            },
            "host_status" => Reply {
                id: request.id,
                answer: match self.status() {
                    Ok(value) => Answer::Ok(value),
                    Err(error) => Answer::Error(error),
                },
            },
            crate::keep_awake::READ_CALL | crate::keep_awake::SET_CALL => Reply {
                id: request.id,
                answer: match self.keep_awake(&request.call, request.args) {
                    Ok(value) => Answer::Ok(value),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::lease::RESERVE_CALL => Reply {
                id: request.id,
                answer: match self.reserve(request.args, peer) {
                    Ok(value) => Answer::Ok(value),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::orchestra::RELOAD_LIMITS_CALL => Reply {
                id: request.id,
                answer: match (peer == Peer::Local && self.local.is_some())
                    .then(crate::local::subsessions)
                    .flatten()
                {
                    Some(subsessions) => {
                        self.api.workbench().set_subsessions(subsessions);
                        Answer::Ok(Value::Null)
                    }
                    None => Answer::Error("Only the local desktop service can reload linked-session limits.".into()),
                },
            },
            nexus_workbench::orchestra::handed_subsessions::SUBSESSIONS_CALL => Reply {
                id: request.id,
                answer: match crate::subsession_settings::take(self.api.workbench(), self.local.is_some(), request.args)
                {
                    Ok(()) => Answer::Ok(Value::Null),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::WORKTREE_ROOTS_CALL => Reply {
                id: request.id,
                answer: match self.worktree_roots(request.args) {
                    Ok(()) => Answer::Ok(Value::Null),
                    Err(error) => Answer::Error(error),
                },
            },
            "host_sign_in" => Reply {
                id: request.id,
                answer: match serde_json::from_value::<SignInBody>(request.args) {
                    Ok(body) => match self.sign_in(&body) {
                        Ok(()) => Answer::Ok(Value::Null),
                        Err(error) => Answer::Error(error),
                    },
                    Err(error) => Answer::Error(format!("Not a sign-in: {error}.")),
                },
            },
            nexus_workbench::mcp_servers::SERVICE_CALL => Reply {
                id: request.id,
                answer: match (
                    self.app_tools(),
                    serde_json::from_value::<nexus_workbench::mcp_servers::Handed>(request.args),
                ) {
                    (Some(tools), Ok(servers)) => {
                        tools.set_servers(servers);
                        Answer::Ok(Value::Null)
                    }
                    (None, _) => Answer::Error("This Nexus host takes no MCP servers from an app.".into()),
                    (_, Err(error)) => Answer::Error(format!("Not a list of MCP servers: {error}.")),
                },
            },
            nexus_workbench::accounts::SERVICE_CALL => Reply {
                id: request.id,
                answer: match self.take_accounts(request.args) {
                    Ok(()) => Answer::Ok(Value::Null),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::app_socket::REPLY_CALL => Reply {
                id: request.id,
                answer: match self.app_tools().and_then(|tools| tools.relay.clone()) {
                    Some(relay) => match relay.answered(&request.args) {
                        Ok(()) => Answer::Ok(Value::Null),
                        Err(error) => Answer::Error(error),
                    },
                    None => Answer::Error("This Nexus host relays no app tools.".into()),
                },
            },
            nexus_workbench::browser_routing::machine::FRAME_CALL => Reply {
                id: request.id,
                answer: match self.browser_frame(request.args, peer).await {
                    Ok(frame) => Answer::Ok(frame),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::provision::CALL => Reply {
                id: request.id,
                answer: match self.provision(request.args).await {
                    Ok(report) => Answer::Ok(report),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::provision::PLAN_KEY_CALL => Reply {
                id: request.id,
                answer: match self.plan_host().and_then(|host| host.plan_key()) {
                    Ok(key) => Answer::Ok(key),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::provision::PLAN_LOGIN_CALL => Reply {
                id: request.id,
                answer: match self.plan_host().and_then(|host| host.take_plan_login(&request.args)) {
                    Ok(()) => Answer::Ok(Value::Null),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::provision::MEMORY_CALL => Reply {
                id: request.id,
                answer: match self.memory_copy(request.args).await {
                    Ok(report) => Answer::Ok(report),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::provision::MEMORY_CHANGES_CALL => Reply {
                id: request.id,
                answer: match self.memory_changes(request.args, peer).await {
                    Ok(next) => Answer::Ok(next),
                    Err(error) => Answer::Error(error),
                },
            },
            DEVICE_KEY_CALL => Reply {
                id: request.id,
                answer: match self.take_device_key(&request.args, peer) {
                    Ok(()) => Answer::Ok(Value::Null),
                    Err(error) => Answer::Error(error),
                },
            },
            call if DEVICE_SETUP_CALLS.contains(&call) => Reply {
                id: request.id,
                answer: match self.device_setup(call, &request.args, peer).await {
                    Ok(value) => Answer::Ok(value),
                    Err(error) => Answer::Error(error),
                },
            },
            "host_folder" => Reply {
                id: request.id,
                answer: match self.folder(&request.args) {
                    Ok(folder) => Answer::Ok(Value::String(folder)),
                    Err(error) => Answer::Error(error),
                },
            },
            nexus_workbench::terminal::SERVICE_CALL => Reply {
                id: request.id,
                answer: match self.terminal(request.args, peer).await {
                    Ok(value) => Answer::Ok(value),
                    Err(error) => Answer::Error(error),
                },
            },
            _ => self.api.answer_as(request, peer.origin(), true).await,
        }
    }

    /// Whether this is the service on a person's computer, with no organization now. A new sign-in reaches the host
    /// first and the sessions a moment later.
    pub(crate) fn signed_out(&self) -> bool {
        let local = self.local.as_ref();
        local.is_some_and(|host| host.session_scope().is_local() || self.api.workbench().scope().is_local())
    }

    /// Whether this is such a service with no organization now, or one that does not know yet whose its sign-in is. It
    /// cannot tell then a session that it does not show from one that it does not have.
    pub(crate) fn cannot_tell(&self) -> bool {
        self.signed_out() || self.api.workbench().person_unknown()
    }

    /// A call names its session as `threadId`. For one that this host does not show now, the answer is the same as for
    /// one it does not have, as in version 2: with no sign-in, that it cannot tell. A session of another store, such as
    /// another computer's, is not decided here.
    async fn shows_session(&self, args: &Value) -> Result<(), String> {
        let Some(named) = args.get("threadId").and_then(Value::as_str) else {
            return Ok(());
        };
        let id = named.to_owned();
        let workbench = self.api.workbench().clone();
        let could_not_tell = self.cannot_tell();
        let shown = nexus_task::spawn_blocking(move || {
            Ok::<_, String>(workbench.holds_session(&id)? || !workbench.has_session(&id)?)
        })
        .await
        .map_err(|error| error.to_string())??;
        if shown {
            Ok(())
        } else if self.signed_out() {
            Err(SIGNED_OUT.into())
        } else if could_not_tell || self.cannot_tell() {
            Err(NOT_KNOWN_YET.into())
        } else {
            Err(format!("No session {named}."))
        }
    }

    /// `host_browser_frame`: a frame of the machine's own browser for the person's app (`crate::cloud_browser`). Only the
    /// person's own app sees it, as with a shell.
    async fn browser_frame(&self, args: Value, peer: Peer) -> Result<Value, String> {
        if !peer.is_the_person() {
            return Err("Only the person's own app sees this machine's browser.".into());
        }
        let relay = self.app_tools().and_then(|tools| tools.relay.clone());
        let browsers = relay
            .as_ref()
            .and_then(|relay| relay.browsers().cloned())
            .ok_or("This Nexus host runs no browser of its own.")?;
        browsers.frame(args).await
    }

    /// A `wb_shell_*` call: a shell is the person's own, so only the person's own app opens or reaches one.
    async fn shell(&self, call: &str, args: Value, peer: Peer) -> Result<Value, String> {
        if !peer.is_the_person() {
            return Err("Only the person's own app opens a shell here.".into());
        }
        let shells = self
            .shells
            .as_ref()
            .filter(|_| self.local.is_none())
            .ok_or("This Nexus host opens no shells: the app runs its own.")?;
        let workbench = self.api.workbench();
        shells
            .answer(call, args, |thread, project| match (thread, project) {
                (Some(thread), _) => workbench.folder(thread),
                (None, Some(project)) => Ok(std::path::PathBuf::from(workbench.project(project)?.path)),
                (None, None) => Err("Name a session or a project.".into()),
            })
            .await
    }

    /// The host that takes a plan login from its person's app ([`crate::plan_from_app`]): a cloud machine's.
    fn plan_host(&self) -> Result<&Arc<crate::gateway::HeadlessHost>, String> {
        self.tools_host
            .as_ref()
            .filter(|_| self.provision.is_some())
            .ok_or_else(|| "This Nexus host takes no plan sign-in.".into())
    }

    /// `host_provision`: a cloud machine's setup from the app ([`crate::provision`]), off the async threads.
    async fn provision(&self, args: Value) -> Result<Value, String> {
        let places = self
            .provision
            .clone()
            .ok_or("The desktop app's own service takes no machine setup.")?;
        // A person's own server is not a cloud machine: nothing of a cloud machine's setup goes on it. A success, since
        // the app drops a connection whose setup fails.
        if places.root.join(crate::files::PAIRED).exists() {
            return Ok(json!({ "skipped": "a paired server takes no cloud machine setup" }));
        }
        let provision = serde_json::from_value::<nexus_workbench::provision::HostProvision>(args)
            .map_err(|e| format!("Not a machine setup: {e}."))?;
        if let Some(secrets) = self.tools_host.as_ref().and_then(|host| host.history_secrets()) {
            let github = provision.github.as_ref().and_then(|github| github.token.as_deref());
            secrets.remember(github.map(str::trim));
            let accounts = provision.plan_accounts.iter();
            secrets.remember(accounts.filter_map(|account| account.token.as_deref()).map(str::trim));
        }
        let report = nexus_task::spawn_blocking(move || crate::provision::apply(&places, &provision))
            .await
            .map_err(|e| format!("The machine setup stopped: {e}"))??;
        // The person's credentials are in place now: the repository's `.agents/resume` runs (nothing before the setup is ready).
        self.api.resume_cloud();
        Ok(report)
    }

    /// `host_memory`: the read-only copy of the person's notes that the app sends with a new cloud session
    /// (`nexus_agent_memory::Store::install_copy`). A cloud machine only: the app's own service reads the person's store,
    /// and a person's own server keeps no copy.
    async fn memory_copy(&self, args: Value) -> Result<Value, String> {
        let places = self
            .provision
            .as_ref()
            .filter(|places| places.root.join("cloud.json").exists())
            .ok_or("Only a cloud machine keeps a copy of your notes.")?;
        let copy = serde_json::from_value::<nexus_agent_memory::CloudNotes>(args)
            .map_err(|e| format!("Not a copy of shared notes: {e}."))?;
        let store = nexus_agent_memory::Store::new(places.root.join(crate::files::MEMORY_COPY));
        let report = json!({ "notes": copy.notes.len(), "leftOut": copy.left_out });
        let queue = self.memory_queue();
        nexus_task::spawn_blocking(move || match queue {
            // With the changes the app has not taken yet, so the copy hides none of them.
            Some(queue) => queue.install(copy),
            None => store.install_copy(&copy),
        })
        .await
        .map_err(|e| format!("Keeping the notes stopped: {e}"))?
        .map_err(|e| format!("Could not keep the notes: {e}"))?;
        Ok(report)
    }

    /// A session's folder (`{ threadId, repo }`, as the git panel names a repository inside it): the desktop app's
    /// service only, whose folders are on the app's own computer.
    fn folder(&self, args: &Value) -> Result<String, String> {
        if self.local.is_none() {
            return Err("Only the desktop app's own service says where its folders are.".into());
        }
        let thread = args
            .get("threadId")
            .and_then(Value::as_str)
            .ok_or("Say which session.")?;
        let repo = args.get("repo").and_then(Value::as_str);
        let folder = self.api.workbench().git_folder(thread, repo)?;
        Ok(folder.to_string_lossy().into_owned())
    }

    /// `host_accounts`: Settings saved the plan accounts or rotation in the app whose service this is.
    fn take_accounts(&self, args: Value) -> Result<(), String> {
        if self.local.is_none() {
            return Err("This Nexus host takes no plan accounts from an app.".into());
        }
        let choices = parse_choices(args)?;
        self.api.workbench().apply_account_choices(&choices);
        self.hub.agents.moved();
        Ok(())
    }

    /// The desktop app's sign-in, for its own service: agents start on it from now on, its organization's sessions
    /// are the ones shown, and the Nexus sessions a crash left open are ended with it.
    pub fn sign_in(&self, body: &SignInBody) -> Result<(), String> {
        let host = self.own_service()?;
        host.own_account().apply_from_app(|| {
            self.apply_sign_in(host, body)?;
            self.begin_work();
            Ok(())
        })
    }

    /// An app's sign-in that brings no settings (`signInEngine`): the settings an app or this service handed over
    /// before stay. Another person's account ends the session sync, which goes on once an app hands its device key over
    /// again.
    ///
    /// `same_person`: the sign-in before is the same person's, so the runs started on it go on with their tools while
    /// it waits in the background ([`crate::gateway::HeadlessHost::sign_in_keeping`]), and session sync goes on.
    pub(crate) fn sign_in_account(
        &self,
        gateway: &str,
        token: &str,
        org: &str,
        same_person: bool,
    ) -> Result<(), String> {
        let host = self.own_service()?;
        let body = SignInBody {
            gateway: gateway.into(),
            token: token.into(),
            scope: format!("{gateway}|{org}"),
            device_key: None,
            mcp: None,
            accounts: None,
            branch_prefix: None,
        };
        host.own_account().apply_from_app(|| {
            // The device key is this computer's at the Gateway, for the person (their devices are theirs at Gateway, in
            // every organization): the same person keeps syncing with it at once, each organization with its own sign-in
            // (`LocalSync::current`). Another person, or another Gateway, syncs nothing until the app hands its key over.
            let same_gateway = host.gateway() == gateway.trim_end_matches('/');
            let changed = self.apply_account_keeping(host, &body, same_person)?;
            if changed && !(same_person && same_gateway) {
                host.local_sync().set_device(None);
            }
            let workbench = self.api.workbench();
            workbench.set_scope(&body.scope);
            // A sign-in kept for no run goes at once.
            nexus_workbench::sign_ins::release(workbench);
            self.begin_work();
            Ok(())
        })
    }

    /// An app that signs the service in with `signInEngine` hands this computer's device key here, after each sign-in
    /// and whenever its session sync turns on or off ([`DEVICE_KEY_CALL`]). `deviceKey` null: the service syncs nothing.
    /// Only the person's own app may: a client through the socket, whose hello carried the host's token.
    pub(crate) fn take_device_key(&self, args: &Value, peer: Peer) -> Result<(), String> {
        if peer != Peer::Local {
            return Err(DEVICE_KEY_REFUSED.into());
        }
        let host = self.own_service()?;
        let text = match args.get("deviceKey") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text.as_str()),
            Some(_) => return Err(NOT_A_DEVICE_KEY.into()),
        };
        if text.is_some_and(|text| crate::session_sync::key_from_text(text).is_none()) {
            return Err(NOT_A_DEVICE_KEY.into());
        }
        if host.signed_in().1.is_empty() {
            return Err(SIGNED_OUT_KEY.into());
        }
        host.local_sync().set_device(text);
        Ok(())
    }

    /// A `host_device_*` call ([`DEVICE_SETUP_CALLS`]): the person's app on this computer sets this computer up as one of
    /// their devices, with the key store this service keeps (`nexus_workbench::session_sync::device_setup`). Only that
    /// app may: a client Gateway relays cannot confirm an approver, trust Gateway's list or approve a device.
    async fn device_setup(&self, call: &str, args: &Value, peer: Peer) -> Result<Value, String> {
        if peer != Peer::Local {
            return Err(DEVICE_SETUP_REFUSED.into());
        }
        self.own_service()?;
        let text = |name: &str| {
            args.get(name)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| format!("Name the {name}."))
        };
        let workbench = self.api.workbench();
        fn json<T: serde::Serialize>(value: Result<T, String>) -> Result<Value, String> {
            value.and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
        }
        match call {
            DEVICE_STANDING_CALL => json(workbench.device_standing().await),
            DEVICE_CONFIRM_APPROVER_CALL => json(workbench.confirm_device_approver(text("approverId")?).await),
            DEVICE_CARRY_APPROVER_CALL => json(
                workbench
                    .carry_device_approver(std::path::Path::new(text("from")?))
                    .await,
            ),
            DEVICE_TRUST_GATEWAY_CALL => json(workbench.trust_gateway_devices().await),
            DEVICE_APPROVE_CALL => json(
                workbench
                    .approve_device(text("code")?)
                    .await
                    .map(|name| json!({ "name": name })),
            ),
            _ => Err(DEVICE_SETUP_REFUSED.into()),
        }
    }

    /// An app signs the service out (`signOutEngine`), and the service keeps running.
    pub(crate) fn sign_out_account(&self) -> Result<(), String> {
        let host = self.own_service()?;
        host.own_account().sign_out(|| self.end_sign_in(host));
        Ok(())
    }

    /// The service's own sign-in ([`crate::own_account`]). It does nothing once an app has signed the service in.
    pub(crate) fn sign_in_own(&self, body: &SignInBody) -> Result<(), String> {
        let host = self.own_service()?;
        host.own_account().own(|| {
            self.apply_sign_in(host, body)?;
            self.begin_work();
            Ok(())
        })
    }

    /// As [`Server::sign_in_own`], for the organization Gateway named the last time. The person sees and uses their
    /// sessions. What starts by itself waits for Gateway's answer.
    pub(crate) fn sign_in_remembered(&self, body: &SignInBody) -> Result<(), String> {
        let host = self.own_service()?;
        host.own_account().remembered(|| {
            self.apply_sign_in(host, body)?;
            self.api.workbench().hold_cut_turns();
            Ok(())
        })
    }

    /// Whether the service runs on a sign-in that Gateway has not answered for yet ([`crate::own_account`]).
    pub(crate) fn runs_on_remembered(&self) -> bool {
        self.local
            .as_ref()
            .is_some_and(|host| host.own_account().is_remembered())
    }

    /// Gateway answered that the remembered sign-in is still good, for the same organization.
    pub(crate) fn remembered_is_good(&self) -> Result<(), String> {
        self.own_service()?.own_account().own(|| {
            self.begin_work();
            Ok(())
        })
    }

    /// Gateway answered that the remembered sign-in is not good.
    pub(crate) fn remembered_is_refused(&self) {
        if let Some(host) = &self.local {
            host.own_account().refused(|| self.end_sign_in(host));
        }
    }

    fn end_sign_in(&self, host: &crate::gateway::HeadlessHost) {
        host.sign_out();
        host.local_sync().set_device(None);
        self.api.workbench().set_scope(&host.scope());
    }

    /// Until the service has tried to sign itself in ([`crate::own_account`]); at once on any other host.
    pub(crate) async fn own_first_try(&self) {
        if let Some(host) = &self.local {
            host.own_account().first_try().await;
        }
    }

    fn own_service(&self) -> Result<&Arc<crate::gateway::HeadlessHost>, String> {
        self.local
            .as_ref()
            .ok_or_else(|| "This Nexus host signs in with `nexus-host login`.".into())
    }

    /// Puts the account of `body` in place. True: it is another one than before.
    fn apply_account(&self, host: &crate::gateway::HeadlessHost, body: &SignInBody) -> Result<bool, String> {
        self.apply_account_keeping(host, body, false)
    }

    /// [`Server::apply_account`]; `same_person` keeps the sign-in before for its runs
    /// ([`crate::gateway::HeadlessHost::sign_in_keeping`]).
    fn apply_account_keeping(
        &self,
        host: &crate::gateway::HeadlessHost,
        body: &SignInBody,
        same_person: bool,
    ) -> Result<bool, String> {
        if nexus_workbench::session_scope::SessionScope::decode(&body.scope).is_local() {
            return Err("Choose a Nexus organization to sign in to.".into());
        }
        host.own_account().check_gateway(&body.gateway)?;
        if host.app_tools().is_some_and(|tools| tools.relay.is_none()) {
            return Err(
                "The background service could not open its tools socket. Restart the service before signing in.".into(),
            );
        }
        let changed = host.signed_in() != owner(body);
        host.sign_in_keeping(&body.gateway, &body.token, &body.scope, same_person);
        // An app that hands over no accounts has them in the settings that it named.
        if body.accounts.is_none()
            && let (Some(settings), Some((_, org))) = (host.settings(), body.scope.rsplit_once('|'))
        {
            settings.enter_org(org, self.api.workbench());
            self.hub.agents.moved();
        }
        if changed {
            self.hub.push(nexus_workbench::secret_files::CHANGED, &Value::Null);
        }
        Ok(changed)
    }

    /// Goes on with the turns of the shown sessions that a stop cut, and ends the sessions a crash left open.
    fn begin_work(&self) {
        let workbench = self.api.workbench().clone();
        // The service started before it knew whose sessions to look at: the turns its last stop cut go on now.
        workbench.resume_cut_turns();
        // Once per run: the list of lost sessions is taken by the first call.
        nexus_task::spawn(async move { workbench.end_lost_sessions().await });
    }

    fn apply_sign_in(&self, host: &crate::gateway::HeadlessHost, body: &SignInBody) -> Result<(), String> {
        self.apply_account(host, body)?;
        host.local_sync().set_device(body.device_key.as_deref());
        if let Some(tools) = host.app_tools() {
            tools.set_servers(body.mcp.clone().unwrap_or_default());
        }
        let workbench = self.api.workbench();
        if let Some(choices) = &body.accounts {
            workbench.apply_account_choices(choices);
            self.hub.agents.moved();
        }
        if let Some(prefix) = &body.branch_prefix
            && let Err(error) = workbench.set_branch_prefix(prefix)
        {
            eprintln!("nexus-host: the branch prefix of the app's settings: {error}");
        }
        workbench.set_scope(&body.scope);
        Ok(())
    }

    /// `host_terminal`: the person's action on a session's shared terminal, from the app's window. Only a host whose
    /// sessions have the shared terminal takes it: the app's own service, a person's own server and a cloud machine.
    /// Only the person's own app takes these actions ([`Peer::is_the_person`]), as with shells: a client that passed
    /// the hello's token, or one Gateway relays after it checked the person.
    async fn terminal(&self, args: Value, peer: Peer) -> Result<Value, String> {
        if !peer.is_the_person() {
            return Err(NOT_THE_PERSON_TERMINAL.into());
        }
        if !self
            .api
            .workbench()
            .features()
            .iter()
            .any(|feature| feature == nexus_workbench::terminal::FEATURE)
        {
            return Err("terminal_unavailable: This Nexus host takes no terminal actions from an app.".into());
        }
        let call = parse_terminal_call(args)?;
        self.api
            .workbench()
            .terminal(&call.thread_id, &call.op, call.args, true)
            .await
    }

    /// The hello's fields, the sessions whose agent is working or waiting for the person (`sessions`), how many turns
    /// that is (`runningTurns`), the scopes with any agent running (`liveScopes`) and how many in each (`liveRuns`),
    /// and when the last turn ended
    /// (`idleSince`, unix ms; the host's start if none has; null while a turn runs).
    pub fn status(&self) -> Result<Value, String> {
        let threads = self.api.workbench().threads()?;
        let running: Vec<Value> = threads
            .iter()
            .filter(|t| busy(t.status))
            .map(|t| json!({ "id": t.id, "title": t.title, "status": t.status.as_str() }))
            .collect();
        let running_turns = running.len();
        let mut status = serde_json::to_value(&self.info).map_err(|e| e.to_string())?;
        status["sessions"] = Value::Array(running);
        // The machine's lease ([`nexus_workbench::lease`]): each activity that holds the computer awake, wake-ups
        // included, and the app's keep-awake setting chooses which count. `activeWork` stays for older apps, which read
        // only it, and for a host's replacement. Both leave out the machine's setup, which `wb_cloud_setup` reports.
        let lease = self.api.workbench().lease();
        status["activeWork"] = json!(lease.held_past_setup());
        status["holds"] = json!(self.api.workbench().holds_of(&lease));
        // Additive: an older app ignores them. `idleSince` is null while a turn runs.
        status["runningTurns"] = json!(running_turns);
        // Every organization with an agent running, shown or not: the app keeps a token it switched away from until
        // no agent started with it runs.
        status["liveScopes"] = json!(self.api.workbench().live_scopes());
        // How many agents run in each of them (`{"<gateway>|<org>": 2}`), for the "2 running" next to an organization.
        status["liveRuns"] = json!(nexus_workbench::sign_ins::live_runs_by_scope(self.api.workbench()));
        status["idleSince"] = json!(
            self.hub
                .activity
                .lock()
                .ok()
                .and_then(|mut activity| activity.idle_since(running_turns, now_ms()))
        );
        status["interactedAt"] = json!(self.hub.interacted_at());
        Ok(status)
    }

    /// `host_keep_awake` and `host_keep_awake_set` ([`crate::keep_awake`]).
    fn keep_awake(&self, call: &str, args: Value) -> Result<Value, String> {
        let workbench = self.api.workbench();
        let awake = crate::keep_awake::of(workbench)?;
        if call == crate::keep_awake::SET_CALL {
            crate::keep_awake::apply(&awake, args, now_ms(), |session| workbench.session_open(session))?;
            // Gateway hears the change at once, not up to a minute later.
            self.hub.ask_beat();
        }
        let threads = workbench.threads()?;
        let lease = workbench.lease();
        let now = now_ms();
        let turning = turning(&threads, &lease);
        let judged = {
            let mut activity = self
                .hub
                .activity
                .lock()
                .map_err(|_| "The host's activity is unavailable.")?;
            self.judge(&threads, &lease, &turning, &mut activity, false, now)
        };
        Ok(crate::keep_awake::read(&awake, &lease.asking(), &judged.items, now))
    }

    /// What holds the machine now ([`Judged`]), judged by the person's settings from Gateway. The machine limit reads
    /// the heartbeat's clock of how long work has held the machine: a heartbeat moves it (`advance`), a read does not.
    fn judge(
        &self,
        threads: &[ThreadSummary],
        lease: &Lease,
        turning: &HashSet<&str>,
        activity: &mut Activity,
        advance: bool,
        now: i64,
    ) -> Judged {
        let awake = self.api.workbench().machine_awake();
        let hold = awake.as_ref().and_then(|awake| awake.hold(now));
        let settings = awake.as_ref().and_then(|awake| awake.cloud_settings());
        let titles: HashMap<&str, &str> = threads.iter().map(|t| (t.id.as_str(), t.title.as_str())).collect();
        let title = |id: &str| titles.get(id).map(|title| title.to_string()).unwrap_or_default();
        let mut items = running::running(lease, hold.as_ref(), settings.as_ref(), &title);
        let held = !turning.is_empty() || items.iter().any(|item| item.counted);
        let held_since = if advance {
            activity.held(held, now)
        } else {
            activity.held_since.filter(|_| held)
        };
        if running::past_machine_limit(settings.as_ref(), held_since, activity.interacted, now) {
            running::limit_machine(&mut items);
        }
        let agent_counts = items
            .iter()
            .any(|item| item.kind == running::Kind::AgentRequest && item.counted);
        let held_until = hold
            .filter(|hold| hold.by == HeldBy::Person || agent_counts)
            .map(|hold| hold.until);
        Judged { items, held_until }
    }

    /// What a cloud machine's heartbeat sends: whether the machine's lease holds work now, since when it has held none,
    /// the person's last call, when the next scheduled run is due, until when a hold keeps the machine awake, and what
    /// holds it item by item.
    pub fn heartbeat(&self) -> Result<Heartbeat, String> {
        let workbench = self.api.workbench();
        let awake = workbench.machine_awake();
        let now = now_ms();
        let next_run_at = workbench.next_wake_at(now);
        // A host that cannot read its sessions cannot tell that nothing runs: it says busy rather than let a command
        // be cut. Without a report Gateway would sleep the machine once the host is silent for long enough.
        let threads = match workbench.threads() {
            Ok(threads) => threads,
            Err(error) => {
                eprintln!("nexus-host: heartbeat: the sessions are unreadable, so the machine stays busy: {error}");
                return Ok(Heartbeat {
                    busy: true,
                    agent_idle_since: None,
                    interacted_at: self.hub.interacted_at(),
                    next_run_at,
                    held_until: awake.and_then(|awake| awake.hold(now)).map(|hold| hold.until),
                    running: Vec::new(),
                });
            }
        };
        // Read before the activity's lock: it looks at the sessions and the shells.
        let lease = workbench.lease();
        let turning = turning(&threads, &lease);
        let mut activity = self
            .hub
            .activity
            .lock()
            .map_err(|_| "The host's activity is unavailable.")?;
        let judged = self.judge(&threads, &lease, &turning, &mut activity, true, now);
        // Work that holds the machine past the turns its sessions' status shows: a question to the person within its
        // answer wait, a command, a sub-agent. Its idle time starts when it stops. An agent's request to stay awake
        // is reported on its own (`heldUntil`).
        let background = held_past_turns(&judged.items, &turning);
        let busy = !turning.is_empty() || background;
        activity.reported_busy = busy;
        Ok(Heartbeat {
            busy,
            agent_idle_since: activity.agent_idle_since(turning.len(), background, now),
            interacted_at: activity.interacted,
            next_run_at,
            held_until: judged.held_until,
            running: judged.items,
        })
    }

    /// Applies the settings of a heartbeat's answer ([`nexus_workbench::machine_awake::CloudSettings::of_answer`]):
    /// none from an older Gateway. When they changed, the next heartbeat goes at once, so Gateway hears what holds the
    /// machine under them.
    pub fn apply_heartbeat_answer(&self, answer: &Value) {
        let Some(awake) = self.api.workbench().machine_awake() else {
            return;
        };
        let settings = nexus_workbench::machine_awake::CloudSettings::of_answer(answer);
        match awake.apply_cloud_settings(settings) {
            Ok(true) => self.hub.ask_beat(),
            Ok(false) => {}
            Err(error) => eprintln!("nexus-host: heartbeat: {error}"),
        }
    }

    /// `host_reserve`: reserves the machine for a stop ([`nexus_workbench::Workbench::reserve`]). Refused, with what holds it, while
    /// work holds the machine. Granted, new turns stay out until the host stops, or for
    /// [`nexus_workbench::lease::RESERVE_FOR`]. On a bot's machine only Gateway's own stream reserves it for an update.
    fn reserve(&self, args: Value, peer: Peer) -> Result<Value, String> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(rename = "for")]
            why: Reserve,
        }
        let Args { why } = serde_json::from_value(args).map_err(|error| format!("Not a reservation: {error}."))?;
        self.api
            .workbench()
            .reserve_from(why, peer.origin())
            .map_err(|busy| busy.to_string())?;
        Ok(json!({ "reservedMs": nexus_workbench::lease::RESERVE_FOR.as_millis() as u64 }))
    }
}

/// Until `stop` turns true (or its sender is gone).
pub(crate) async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopped| *stopped).await;
}

/// Accepts connections on `listener` until `stop` turns true.
#[cfg(unix)]
pub async fn serve_unix(listener: UnixListener, server: Arc<Server>, mut stop: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            _ = stopped(&mut stop) => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    nexus_task::spawn(connection(stream, server.clone(), stop.clone()));
                }
                Err(error) => {
                    eprintln!("nexus-host: accept: {error}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
        }
    }
}

/// [`serve_unix`] on a loopback port, for a server whose SSH does not forward sockets.
pub async fn serve_tcp(listener: TcpListener, server: Arc<Server>, mut stop: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            _ = stopped(&mut stop) => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, peer)) if peer.ip().is_loopback() => {
                    nexus_task::spawn(connection(stream, server.clone(), stop.clone()));
                }
                Ok(_) => {}
                Err(error) => {
                    eprintln!("nexus-host: accept: {error}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
        }
    }
}

/// Refuses an upgrade from a browser (it carries `Origin`; the app's own client never does).
#[allow(clippy::result_large_err)]
fn refuse_browsers(request: &Upgrade, response: Response) -> Result<Response, ErrorResponse> {
    if request.headers().contains_key("origin") {
        let mut refused = ErrorResponse::new(Some("Browsers may not connect to the Nexus host.".into()));
        *refused.status_mut() = StatusCode::FORBIDDEN;
        return Err(refused);
    }
    Ok(response)
}

fn text(value: &impl Serialize) -> Message {
    Message::text(serde_json::to_string(value).unwrap_or_default())
}

fn close(code: CloseCode, reason: &str) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.to_string().into(),
    }))
}

/// Why a `host_terminal` from a client that is not the person's own app is refused.
pub const NOT_THE_PERSON_TERMINAL: &str =
    "terminal_unavailable: Only the person's own app takes terminal actions here.";

/// A `host_terminal` call's body.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TerminalCall {
    thread_id: String,
    op: String,
    #[serde(default)]
    args: Value,
}

fn parse_terminal_call(args: Value) -> Result<TerminalCall, String> {
    serde_json::from_value(args).map_err(|error| format!("Not a terminal action: {error}."))
}

/// Why a client Gateway relays may not make `call`: Settings' MCP servers with their secrets, and the app's answers to
/// its agents' tool calls, come only from the person's own app over SSH, whose hello carried the host's token. A cloud
/// machine (`on_cloud`) takes both through Gateway's relay, which lets only the machine's owner in; a paired server does
/// not. None: it may.
pub fn relayed_refusal(relayed: bool, on_cloud: bool, call: &str) -> Option<&'static str> {
    if !relayed || on_cloud {
        return None;
    }
    match call {
        nexus_workbench::mcp_servers::SERVICE_CALL => Some(RELAYED_MCP_SERVERS),
        nexus_workbench::app_socket::REPLY_CALL
        | nexus_workbench::secret_files::SNAPSHOT
        | nexus_workbench::secret_files::REVOKE => Some(RELAYED_APP_REPLY),
        _ => None,
    }
}

/// The refusals of [`relayed_refusal`].
pub const RELAYED_MCP_SERVERS: &str = "A client Gateway relays hands this Nexus host no MCP servers.";
pub const RELAYED_APP_REPLY: &str = "A client Gateway relays answers no tool calls of this Nexus host's agents.";

/// The call by which the person's app hands its own service this computer's device key ([`Server::take_device_key`]),
/// as `host_sign_in`'s `deviceKey` does for an app that signs the service in that way.
pub const DEVICE_KEY_CALL: &str = "host_device_key";
const DEVICE_KEY_REFUSED: &str = "Only the Nexus app on this computer hands this host a device key.";
const NOT_A_DEVICE_KEY: &str = "Not a device key.";
const SIGNED_OUT_KEY: &str = "Sign the Nexus service in before handing it a device key.";

/// This computer's standing as one of the person's devices: the trust Gateway offers and this computer follows, and
/// whether its approver is confirmed.
pub const DEVICE_STANDING_CALL: &str = "host_device_standing";
/// The person compared the approver's code (`approverId`) with that device's own screen.
pub const DEVICE_CONFIRM_APPROVER_CALL: &str = "host_device_confirm_approver";
/// The confirmation of this computer's approver, from another app's key store on this computer (`from`), when it is
/// this person's, for this device and for the approver Gateway lists now.
pub const DEVICE_CARRY_APPROVER_CALL: &str = "host_device_carry_approver";
/// The person opted in to Gateway's own device trust on this computer.
pub const DEVICE_TRUST_GATEWAY_CALL: &str = "host_device_trust_gateway";
/// Approve the device that waits with the code it shows (`code`).
pub const DEVICE_APPROVE_CALL: &str = "host_device_approve";
const DEVICE_SETUP_CALLS: [&str; 5] = [
    DEVICE_STANDING_CALL,
    DEVICE_CONFIRM_APPROVER_CALL,
    DEVICE_CARRY_APPROVER_CALL,
    DEVICE_TRUST_GATEWAY_CALL,
    DEVICE_APPROVE_CALL,
];
const DEVICE_SETUP_REFUSED: &str = "Only the Nexus app on this computer sets this computer up as one of your devices.";

/// Who is at the other end of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Peer {
    /// A client through the socket (or the port): its hello carries the host's token.
    Local,
    /// A client Gateway relays ([`crate::relay`]): Gateway checked who it is, so its hello's token is not. The host
    /// pings it every [`nexus_remote::relay::PING`] and drops it after [`nexus_remote::relay::SILENCE`] with no frame.
    Relayed,
    /// Gateway's own stream ([`crate::relay`]: an `open` with `role: "gateway"` on the control connection, which only
    /// Gateway can write). Served as [`Peer::Relayed`], and also the only peer that may change a session Gateway owns
    /// (`nexus_workbench::gateway_owned`). Its hello answer says `role: "gateway"`, so Gateway knows this host heard it.
    Gateway,
}

impl Peer {
    /// Whether the client is the person's own app: it proved the host's token, or Gateway proved who it is. A new kind
    /// of peer (an agent's, a shared viewer's) must decide here whether it may reach the person's shells.
    pub fn is_the_person(self) -> bool {
        match self {
            Peer::Local | Peer::Relayed | Peer::Gateway => true,
        }
    }

    /// Whether Gateway relays the client: no token in its hello, and pings to keep it.
    pub fn relayed(self) -> bool {
        matches!(self, Peer::Relayed | Peer::Gateway)
    }

    /// Where its calls come from, for a session Gateway owns.
    pub fn origin(self) -> Origin {
        match self {
            Peer::Gateway => Origin::Gateway,
            Peer::Local | Peer::Relayed => Origin::Client,
        }
    }

    /// The hello's answer to this peer: the host's facts, and to Gateway's own stream, its role.
    fn hello_answer(self, info: &impl serde::Serialize) -> Value {
        let mut hello = serde_json::to_value(info).unwrap_or_default();
        if self == Peer::Gateway {
            hello["role"] = json!(ROLE_GATEWAY);
        }
        json!({ "hello": hello })
    }
}

/// The `role` of Gateway's own stream, in the relay's `open` and in the hello's answer.
pub const ROLE_GATEWAY: &str = "gateway";

struct Subscription {
    pushes: broadcast::Receiver<Arc<str>>,
    active: bool,
    authority: Option<(String, String)>,
    /// Set for an app on its own service, until it leaves.
    app: Option<AppHere>,
    /// Set for Nexus Desktop, until it leaves.
    desktop: Option<AppHere>,
    /// An app that named itself: its id, its place in the count until it leaves, and the pushes for it alone.
    named: Option<(String, NamedApp, AppPushes)>,
}

fn owner(body: &SignInBody) -> (String, String) {
    (
        body.scope.clone(),
        nexus_workbench::session_choice::sign_in_identity(&body.token),
    )
}

/// Reads the client's hello; the error is what the client is told.
async fn hello<S>(source: &mut S, server: &Server, peer: Peer) -> Result<Subscription, String>
where
    S: futures::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let first = match tokio::time::timeout(HELLO_TIMEOUT, source.next()).await {
        Ok(Some(Ok(Message::Text(first)))) => first,
        Ok(_) => return Err("Say hello first.".into()),
        Err(_) => return Err("No hello in time.".into()),
    };
    let hello: ClientHello =
        serde_json::from_str(first.as_str()).map_err(|_| "Say hello first, with the token.".to_string())?;
    if peer == Peer::Local && !crate::files::same_token(&hello.hello.token, &server.token) {
        return Err("Wrong token.".into());
    }
    if hello.hello.protocol != PROTOCOL {
        return Err(format!(
            "This Nexus host speaks protocol {PROTOCOL}, not {}: update it.",
            hello.hello.protocol
        ));
    }
    let accepts_secrets = peer == Peer::Local
        && server.local.is_some()
        && hello.hello.sign_in.as_ref().is_some_and(|desktop| {
            desktop
                .features
                .iter()
                .any(|f| f == nexus_workbench::secret_files::SERVICE_FEATURE)
        });
    let is_app = peer == Peer::Local && server.local.is_some() && hello.hello.sign_in.is_some();
    let mut authority = None;
    match hello.hello.sign_in.map(|desktop| desktop.session) {
        Some(HelloSession::SignedIn(sign_in)) => {
            server.sign_in(&sign_in)?;
            authority = Some(owner(&sign_in));
        }
        Some(session @ (HelloSession::Local { .. } | HelloSession::LocalAccountPending { .. })) => {
            let Some(host) = server.local.as_ref().filter(|host| {
                peer == Peer::Local && nexus_workbench::Host::local_providers_opt_in(host.as_ref()).enabled()
            }) else {
                return Err("This Nexus host cannot start a session without a sign-in.".into());
            };
            let (mcp, accounts, pending) = match session {
                HelloSession::Local { mcp, accounts } => (mcp, accounts, false),
                HelloSession::LocalAccountPending { mcp, accounts } => (mcp, accounts, true),
                HelloSession::SignedIn(_) => unreachable!("only local hello variants reach this branch"),
            };
            if pending && host.own_account().is_own() {
                // The app still reads its organization, and hands its sign-in over next: the service keeps its own.
            } else {
                host.own_account().app_signed_out(|| server.end_sign_in(host));
                if host.set_local_account_pending(pending).is_err() {
                    return Err("This Nexus host cannot start a session without a sign-in.".into());
                }
            }
            if let Some(tools) = host.app_tools() {
                tools.set_servers(mcp);
            }
            server.api.workbench().apply_account_choices(&accounts);
            server.hub.agents.moved();
        }
        // A client that is not an app works on the service's own sign-in.
        None => server.own_first_try().await,
    }
    let active = hello
        .hello
        .features
        .iter()
        .any(|f| f == nexus_workbench::secret_files::ACTIVE_FEATURE);
    let raw = hello.hello.features.iter().any(|f| f == RAW_FEATURE);
    Ok(Subscription {
        pushes: if accepts_secrets {
            // The consent cards come on this queue only, so it wins over raw text.
            server.hub.desktop.subscribe()
        } else if raw {
            server.hub.raw.subscribe()
        } else {
            server.hub.subscribe()
        },
        active,
        authority,
        app: is_app.then(|| server.hub.app_joined()),
        // On a cloud machine, only Desktop says this feature. A Desktop from before it counts as away: it takes the
        // notes that waited when it connects.
        desktop: active.then(|| server.hub.desktop_joined()),
        named: hello.hello.app.filter(|app| !app.is_empty()).map(|app| {
            let (guard, pushes) = server.hub.named_app(&app);
            (app, guard, pushes)
        }),
    })
}

/// A stream whose writes fail once they have made no progress for `limit`, so a send to a client that stopped
/// reading ends in an error instead of waiting forever. Reads have no limit: an idle client is a normal one.
pub struct WriteDeadline<S> {
    inner: S,
    limit: Duration,
    /// Started when a write first had to wait; cleared by any write that goes through.
    waiting: Option<Pin<Box<Sleep>>>,
}

impl<S> WriteDeadline<S> {
    pub fn new(inner: S, limit: Duration) -> WriteDeadline<S> {
        WriteDeadline {
            inner,
            limit,
            waiting: None,
        }
    }

    fn went_on<T>(&mut self, poll: Poll<io::Result<T>>, cx: &mut Context<'_>) -> Poll<io::Result<T>> {
        if poll.is_ready() {
            self.waiting = None;
            return poll;
        }
        let limit = self.limit;
        let waiting = self.waiting.get_or_insert_with(|| Box::pin(tokio::time::sleep(limit)));
        match waiting.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the client took no bytes in time",
            ))),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for WriteDeadline<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for WriteDeadline<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let poll = Pin::new(&mut self.inner).poll_write(cx, buf);
        self.went_on(poll, cx)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let poll = Pin::new(&mut self.inner).poll_flush(cx);
        self.went_on(poll, cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let poll = Pin::new(&mut self.inner).poll_shutdown(cx);
        self.went_on(poll, cx)
    }
}

/// One frame may be as large as a message: a client sends each call in one frame. Gateway takes a page of 16 MiB, whose
/// JSON is larger than the 16 MiB that a frame has otherwise.
pub(crate) fn socket_config() -> tokio_tungstenite::tungstenite::protocol::WebSocketConfig {
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default();
    let message = config.max_message_size;
    config.max_frame_size(message)
}

/// One client, from the upgrade until it leaves (or the host stops, or it stops reading for [`WRITE_STALL`]).
pub async fn connection<S>(stream: S, server: Arc<Server>, stop: watch::Receiver<bool>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    connection_with(stream, server, stop, WRITE_STALL).await
}

/// [`connection`] with its own write stall limit (the tests' short one).
pub async fn connection_with<S>(stream: S, server: Arc<Server>, stop: watch::Receiver<bool>, stall: Duration)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let stream = WriteDeadline::new(stream, stall);
    // The upgrade has the hello's deadline too: a peer that connects and sends nothing does not hold a task forever
    // (in `--port` mode any local user can connect).
    let Ok(Ok(ws)) = tokio::time::timeout(
        HELLO_TIMEOUT,
        tokio_tungstenite::accept_hdr_async_with_config(stream, refuse_browsers, Some(socket_config())),
    )
    .await
    else {
        return;
    };
    serve_socket(ws, server, stop, Peer::Local).await
}

/// One client on a WebSocket already upgraded: from the hello until it leaves (or the host stops). A relayed stream
/// comes here straight from [`crate::relay`], in this process.
pub async fn serve_socket<S>(
    ws: tokio_tungstenite::WebSocketStream<S>,
    server: Arc<Server>,
    mut stop: watch::Receiver<bool>,
    peer: Peer,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sink, source) = ws.split();
    let mut source = source.peekable();
    let hello = match crate::v2::speaks(&mut source).await {
        Ok(true) => {
            let limits = crate::v2::limits(&server);
            return crate::v2::serve(sink, source, server, stop, peer, limits).await;
        }
        Ok(false) => hello(&mut source, &server, peer).await,
        Err(_) => Err("No hello in time.".into()),
    };
    // Subscribe before answering the hello so the client gets every update during catch-up.
    let Subscription {
        mut pushes,
        active,
        mut authority,
        app: _app,
        desktop: _desktop,
        named,
    } = match hello {
        Ok(pushes) => pushes,
        Err(error) => {
            let mut refusal = json!({ "error": error });
            // A protocol mismatch still says which host this is, for "Update now"; a wrong token says nothing more.
            if error.starts_with("This Nexus host speaks") {
                refusal["hello"] = serde_json::to_value(&server.info).unwrap_or_default();
            }
            let _ = sink.send(text(&refusal)).await;
            let _ = sink.send(close(CloseCode::Policy, "refused")).await;
            return;
        }
    };
    let (app_id, _named, mut for_app) = match named {
        Some((app, guard, pushes)) => (Some(app), Some(guard), Some(pushes)),
        None => (None, None, None),
    };
    let controls = active
        && relayed_refusal(
            peer.relayed(),
            server.on_cloud(),
            nexus_workbench::secret_files::SNAPSHOT,
        )
        .is_none();
    let mut info = server.info.clone();
    if !controls {
        info.features
            .retain(|f| f != nexus_workbench::secret_files::ACTIVE_FEATURE);
    }
    let changed = json!({"event":nexus_workbench::secret_files::CHANGED,"payload":Value::Null}).to_string();
    // Gateway made this machine for a bot: from now on only Gateway replaces this host.
    if peer == Peer::Gateway {
        server.api.workbench().join_gateway();
    }
    if sink.send(text(&peer.hello_answer(&info))).await.is_err() {
        return;
    }
    let (replies, mut answered) = mpsc::unbounded_channel::<Reply>();
    let relayed = peer.relayed();
    let on_cloud = server.on_cloud();
    let ping = nexus_remote::relay::PING;
    let mut pings = tokio::time::interval_at(tokio::time::Instant::now() + ping, ping);
    let silence = tokio::time::sleep(nexus_remote::relay::SILENCE);
    tokio::pin!(silence);
    loop {
        tokio::select! {
            _ = stopped(&mut stop) => {
                let _ = sink.send(close(CloseCode::Away, "The Nexus host is stopping.")).await;
                return;
            }
            _ = pings.tick(), if relayed => {
                if sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                    return;
                }
            }
            _ = &mut silence, if relayed => return,
            message = source.next() => {
                if relayed {
                    silence.as_mut().reset(tokio::time::Instant::now() + nexus_remote::relay::SILENCE);
                }
                match message {
                Some(Ok(Message::Text(body))) => match serde_json::from_str::<Request>(body.as_str()) {
                    // What only the person's own app may hand the host comes only from a client that passed the
                    // hello's token.
                    Ok(request) if controls && request.call=="host_sign_in" && peer==Peer::Local => {
                        let next=serde_json::from_value::<SignInBody>(request.args.clone()).ok().as_ref().map(owner);
                        let reply=server.answer(request,peer).await;
                        if matches!(&reply.answer,Answer::Ok(_)){
                            authority=next;
                            server.hub.push(nexus_workbench::secret_files::CHANGED,&Value::Null);
                        }
                        let _=replies.send(reply);
                    }
                    Ok(request) if relayed_refusal(relayed, on_cloud, &request.call).is_some() => {
                        let refusal = relayed_refusal(relayed, on_cloud, &request.call).unwrap_or_default();
                        let _ = replies.send(Reply {
                            id: request.id,
                            answer: Answer::Error(refusal.into()),
                        });
                    }
                    Ok(request) if matches!(request.call.as_str(),
                        nexus_workbench::secret_files::SNAPSHOT | nexus_workbench::secret_files::REVOKE) => {
                        if server.local.is_none() {
                            authority=server.tools_host.as_ref().map(|host|host.signed_in());
                        }
                        let relay=server.app_tools().and_then(|tools| tools.relay.clone());
                        // A hello with no sign-in works on the service's own, as its other calls do.
                        let owner=authority.clone().or_else(||server.tools_host.as_ref().map(|host|host.signed_in()));
                        let replies=replies.clone();
                        nexus_task::spawn_blocking(move||{
                            let answer=match (controls,relay,owner) {
                                (true,Some(relay),Some(owner))=>match relay.active_secrets(&owner,&request.call,request.args) {
                                    Ok(value)=>Answer::Ok(value),
                                    Err(error)=>Answer::Error(error),
                                },
                                _=>Answer::Error("Secret controls are unavailable.".into()),
                            };
                            let _=replies.send(Reply{id:request.id,answer});
                        });
                    }
                    // Each call runs on its own: a long one (starting a session) does not hold up the others.
                    Ok(mut request) => {
                        let (server, replies, app) = (server.clone(), replies.clone(), app_id.clone());
                        named_by(&mut request, app.as_deref());
                        let (call, named) = (request.call.clone(), request.args["threadId"].clone());
                        nexus_task::spawn(async move {
                            let reply = server.answer(request, peer).await;
                            if let (Some(app), Answer::Ok(answer)) = (&app, &reply.answer)
                                && let Some(session) = crate::session_apps::held_session(&call, &named, answer)
                            {
                                server.hub.session_apps.held(&session, app);
                            }
                            let _ = replies.send(reply);
                        });
                    }
                    Err(error) => {
                        let refusal = text(&json!({ "error": format!("Not a request: {error}.") }));
                        if sink.send(refusal).await.is_err() {
                            return;
                        }
                    }
                },
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            }},
            Some(reply) = answered.recv() => {
                if sink.send(text(&reply)).await.is_err() {
                    return;
                }
            }
            push = pushes.recv() => match push {
                Ok(push) if !controls && *push==changed => continue,
                Ok(push) => {
                    if sink.send(Message::text(push.to_string())).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let _ = sink.send(close(CloseCode::Again, "Too far behind: reconnect and catch up.")).await;
                    return;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
            push = for_this_app(&mut for_app) => match push {
                Ok((to, push)) if Some(&*to) == app_id.as_deref() => {
                    if sink.send(Message::text(push.to_string())).await.is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let _ = sink.send(close(CloseCode::Again, "Too far behind: reconnect and catch up.")).await;
                    return;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// The next push for one app, for a connection of an app that named itself. Never, for any other.
async fn for_this_app(pushes: &mut Option<AppPushes>) -> Result<(Arc<str>, Arc<str>), broadcast::error::RecvError> {
    match pushes {
        Some(pushes) => pushes.recv().await,
        None => std::future::pending().await,
    }
}

/// Sets `host_memory_changes`' `app` to the app that named itself on this connection, so it takes only the changes of
/// the sessions it holds ([`crate::session_apps`]). A client never names another app there.
fn named_by(request: &mut Request, app: Option<&str>) {
    if request.call != nexus_workbench::provision::MEMORY_CHANGES_CALL {
        return;
    }
    if request.args.is_null() {
        request.args = json!({});
    }
    if let Some(args) = request.args.as_object_mut() {
        match app {
            Some(app) => args.insert("app".into(), json!(app)),
            None => args.remove("app"),
        };
    }
}

/// The `host_accounts` body: the app's list of [`nexus_workbench::accounts::Choice`].
fn parse_choices(args: Value) -> Result<Vec<nexus_workbench::accounts::Choice>, String> {
    serde_json::from_value(args).map_err(|error| format!("Not a list of plan accounts: {error}."))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    pub(crate) fn local_service(enabled: bool) -> Server {
        use crate::gateway::{HeadlessHost, HeadlessMachine};
        use nexus_workbench::{Config, Workbench, process::Shell, store::Store};

        let dir = std::env::temp_dir();
        let hub = Hub::new();
        use nexus_workbench::provider::{LocalProviders, LocalProvidersOptIn};
        let mode = if enabled {
            LocalProvidersOptIn::Enabled(LocalProviders {
                keys: Arc::new(nexus_desktop_core::provider_keys::OsProviderKeys),
            })
        } else {
            LocalProvidersOptIn::Disabled
        };
        let host = Arc::new(HeadlessHost::new(
            None,
            dir.clone(),
            hub.clone(),
            Shell::sh(),
            false,
            mode,
        ));
        let workbench =
            Workbench::new(Store::in_memory().expect("store"), host.clone(), Config::default()).expect("workbench");
        Server {
            api: Api::new(
                workbench,
                Arc::new(HeadlessMachine {
                    home: dir,
                    host: host.clone(),
                }),
            ),
            hub,
            token: "service-test-token".into(),
            info: HostInfo {
                version: "test".into(),
                protocol: PROTOCOL,
                machine: "test".into(),
                org: None,
                features: Vec::new(),
            },
            local: Some(host.clone()),
            provision: None,
            shells: None,
            runners: None,
            tools_host: Some(host),
        }
    }

    /// The app's own service stops on `host_stop` from a client that passed the token; a server's host, or a client
    /// Gateway relays, cannot stop it this way.
    #[tokio::test]
    async fn only_the_app_stops_its_own_service() {
        let stop = |id| Request {
            id,
            call: nexus_remote::local::STOP_CALL.into(),
            args: Value::Null,
        };
        let mut server = local_service(false);
        let refused = server.answer(stop(1), Peer::Relayed).await;
        assert!(matches!(refused.answer, Answer::Error(_)));
        let asked = server.hub.clone();
        let heard = nexus_task::spawn(async move { asked.stop_asked().await });
        assert_eq!(
            server.answer(stop(2), Peer::Local).await.answer,
            Answer::Ok(Value::Null)
        );
        tokio::time::timeout(Duration::from_secs(5), heard)
            .await
            .expect("the stop is heard")
            .expect("the listener ran");
        server.local = None;
        assert!(matches!(
            server.answer(stop(3), Peer::Local).await.answer,
            Answer::Error(_)
        ));
    }

    /// The organization decides for every call that names a session, a read and a change alike.
    #[tokio::test]
    async fn a_call_reaches_only_a_session_that_this_host_shows() {
        use nexus_workbench::store::{Store, ThreadRecord};
        let dir = tempfile::tempdir().expect("folder");
        let store = Store::in_memory().expect("store");
        let project = store.add_project(dir.path(), 1).expect("project");
        let summary = serde_json::from_value(json!({
            "id": "t_acme", "projectId": project.id, "title": "Docs", "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
        }));
        let record = ThreadRecord {
            summary: summary.expect("a session"),
            native_id: "native".into(),
            native_started: false,
            scope: "gw|acme".into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        };
        store.insert_thread(&record).expect("saved");
        let mut server = local_service(false);
        let host = server.local.clone().expect("the app's service");
        let workbench = nexus_workbench::Workbench::new(store, host.clone(), Default::default()).expect("workbench");
        let machine = crate::gateway::HeadlessMachine {
            home: dir.path().into(),
            host: host.clone(),
        };
        server.api = Api::new(workbench.clone(), Arc::new(machine));
        let ask = async |call: &str, more: Value| {
            let mut args = json!({"threadId": "t_acme"});
            args.as_object_mut()
                .expect("fields")
                .extend(more.as_object().cloned().unwrap_or_default());
            let request = Request {
                id: 1,
                call: call.into(),
                args,
            };
            server.answer(request, Peer::Local).await.answer
        };

        let calls = [
            ("wb_thread_events", json!({"afterSeq": 0})),
            ("wb_files", json!({})),
            ("host_folder", json!({})),
            ("wb_thread_update", json!({"title": "Mine"})),
            ("wb_send", json!({"text": "Go on"})),
            ("wb_thread_delete", json!({})),
        ];
        // With no organization it cannot tell. In another one it has no such session.
        workbench.set_scope("|");
        for (call, more) in calls.clone() {
            assert_eq!(ask(call, more).await, Answer::Error(SIGNED_OUT.into()), "{call}");
        }
        host.sign_in("http://127.0.0.1:9", "nxs_t", "gw|other");
        workbench.set_scope("gw|other");
        // Nor before Gateway said whose the sign-in is.
        let events = ("wb_thread_events", json!({"afterSeq": 0}));
        assert_eq!(ask(events.0, events.1).await, Answer::Error(NOT_KNOWN_YET.into()));
        workbench.name_sign_in("nxs_t", "Ada").expect("named");
        for (call, more) in calls {
            assert_eq!(
                ask(call, more).await,
                Answer::Error("No session t_acme.".into()),
                "{call}"
            );
        }

        workbench.set_scope("gw|acme");
        assert_eq!(
            ask("wb_thread_events", json!({"afterSeq": 0})).await,
            Answer::Ok(json!([]))
        );
        assert_eq!(workbench.threads().expect("the sessions")[0].title, "Docs");
    }

    #[tokio::test]
    async fn only_the_apps_own_connection_hands_the_service_a_device_key() {
        let server = local_service(false);
        let host = server.local.as_ref().expect("the app's service");
        let device = nexus_client::e2e::DeviceKey::generate();
        let key = json!({ "deviceKey": nexus_client::e2e::b64u(&device.secret_bytes()[..]) });
        // Signed out, the service has nobody to sync for.
        assert!(server.take_device_key(&key, Peer::Local).is_err());
        host.sign_in("https://gateway.invalid", "nxc_first", "https://gateway.invalid|acme");
        // Only a client whose hello carried the host's token: not one that Gateway relays.
        assert!(server.take_device_key(&key, Peer::Relayed).is_err());
        assert!(
            server
                .take_device_key(&json!({ "deviceKey": "not a key" }), Peer::Local)
                .is_err()
        );
        assert!(server.take_device_key(&json!({ "deviceKey": 7 }), Peer::Local).is_err());
        assert!(!host.local_sync().on());
        let reply = server
            .answer(
                Request {
                    id: 1,
                    call: DEVICE_KEY_CALL.into(),
                    args: key.clone(),
                },
                Peer::Local,
            )
            .await;
        assert!(matches!(reply.answer, Answer::Ok(_)), "{:?}", reply.answer);
        assert!(host.local_sync().on());
        server
            .take_device_key(&json!({ "deviceKey": null }), Peer::Local)
            .expect("taken back");
        assert!(!host.local_sync().on());
    }

    #[tokio::test]
    async fn only_the_apps_own_connection_sets_this_computer_up_as_a_device() {
        let server = local_service(false);
        let host = server.local.as_ref().expect("the app's service");
        host.sign_in("https://gateway.invalid", "nxc_first", "https://gateway.invalid|acme");
        let ask = |call: &str, args: Value, peer: Peer| {
            let request = Request {
                id: 1,
                call: call.into(),
                args,
            };
            let server = &server;
            async move { server.answer(request, peer).await.answer }
        };
        for call in DEVICE_SETUP_CALLS {
            let args = json!({ "approverId": "dev_a", "from": "/nowhere", "code": "ABCD" });
            for peer in [Peer::Relayed, Peer::Gateway] {
                assert_eq!(
                    ask(call, args.clone(), peer).await,
                    Answer::Error(DEVICE_SETUP_REFUSED.into()),
                    "{call}"
                );
            }
            // The app's own connection reaches the engine, which has no session sync without a device key.
            assert_eq!(
                ask(call, args, Peer::Local).await,
                Answer::Error(nexus_workbench::session_sync::device_setup::NOT_READY.into()),
                "{call}"
            );
        }
        assert_eq!(
            ask(DEVICE_APPROVE_CALL, json!({}), Peer::Local).await,
            Answer::Error("Name the code.".into())
        );
    }

    #[tokio::test]
    async fn session_sync_goes_on_for_the_same_person_only() {
        let server = local_service(false);
        let host = server.local.as_ref().expect("the app's service");
        let device = nexus_client::e2e::DeviceKey::generate();
        let key = json!({ "deviceKey": nexus_client::e2e::b64u(&device.secret_bytes()[..]) });
        let gateway = "https://gateway.invalid";
        server
            .sign_in_account(gateway, "nxc_acme", "acme", false)
            .expect("signed in");
        server.take_device_key(&key, Peer::Local).expect("handed");
        // The same person in another of their organizations, with the new token Gateway's switch made, and back.
        server
            .sign_in_account(gateway, "nxc_beta", "beta", true)
            .expect("moved");
        assert!(host.local_sync().on());
        server.sign_in_account(gateway, "nxc_acme", "acme", true).expect("back");
        assert!(host.local_sync().on());
        // The same person at another Gateway: the key is the one Gateway's.
        server
            .sign_in_account("https://other.invalid", "nxc_other", "acme", true)
            .expect("elsewhere");
        assert!(!host.local_sync().on());
        // Another person: the key was handed over for the one before.
        server.sign_in_account(gateway, "nxc_ada", "acme", false).expect("ada");
        server.take_device_key(&key, Peer::Local).expect("handed");
        server.sign_in_account(gateway, "nxc_bob", "acme", false).expect("bob");
        assert!(!host.local_sync().on());
        // A sign-out ends it too.
        server.take_device_key(&key, Peer::Local).expect("handed");
        server.sign_out_account().expect("signed out");
        assert!(!host.local_sync().on());
    }

    #[tokio::test]
    async fn local_service_reloads_the_watch_notice_limit() {
        let server = local_service(false);
        crate::local::set_subsessions_source(|| {
            serde_json::from_value::<nexus_desktop_core::settings::Settings>(json!({"watchNoticeLimit": 27}))
                .expect("saved Desktop settings")
                .subsessions()
        });
        let workbench = server.api.workbench();
        assert_eq!(workbench.watch_notice_limit().cap(), None);
        let reply = server
            .answer(
                Request {
                    id: 1,
                    call: nexus_workbench::orchestra::RELOAD_LIMITS_CALL.into(),
                    args: json!({}),
                },
                Peer::Local,
            )
            .await;
        assert_eq!(reply.answer, Answer::Ok(Value::Null));
        assert_eq!(workbench.watch_notice_limit().cap(), Some(27));
    }

    /// A session Gateway owns: a client's change to it is refused before any host or `wb_*` call runs, whatever names
    /// it; reads and answers to its agent still pass, and so does all of Gateway's own stream.
    #[tokio::test]
    async fn only_gateways_own_stream_changes_a_session_gateway_owns() {
        let mut server = local_service(false);
        server.local = None;
        server.api.workbench().set_gateway_owner("t_bot").expect("owner");
        let call = |name: &str, args: &Value| Request {
            id: 1,
            call: name.into(),
            args: args.clone(),
        };
        let refused = |reply: Reply| matches!(&reply.answer, Answer::Error(e) if e.starts_with("gateway_owned:"));
        let changes = [
            ("wb_send", json!({"threadId": "t_bot", "text": "hi", "images": []})),
            ("wb_interrupt", json!({"threadId": "t_bot"})),
            ("wb_thread_update", json!({"threadId": "t_bot", "model": "other"})),
            ("wb_queue_steer", json!({"threadId": "t_bot", "seq": 3})),
            ("wb_stop", json!({"threadId": "t_bot", "restart": false})),
            (
                "wb_app_action",
                json!({"client": "c", "id": "archive", "args": {"sessions": ["t_bot"]}}),
            ),
            (nexus_workbench::terminal::SERVICE_CALL, json!({"threadId": "t_bot"})),
        ];
        for (name, args) in &changes {
            for peer in [Peer::Relayed, Peer::Local] {
                assert!(
                    refused(server.answer(call(name, args), peer).await),
                    "{name} from {peer:?}"
                );
            }
            assert!(
                !refused(server.answer(call(name, args), Peer::Gateway).await),
                "{name} from Gateway"
            );
        }
        let open = [
            ("wb_thread_page", json!({"threadId": "t_bot"})),
            (
                "wb_approve",
                json!({"threadId": "t_bot", "requestId": "r", "decision": "allow"}),
            ),
            ("wb_interrupt", json!({"threadId": "t_other"})),
        ];
        for (name, args) in &open {
            assert!(!refused(server.answer(call(name, args), Peer::Relayed).await), "{name}");
        }
    }

    /// A fresh bot machine (G42): once Gateway's own stream has spoken, an app's `host_reserve` for an update is refused,
    /// though no conversation is on the host yet; Gateway's own is granted.
    #[tokio::test]
    async fn after_gateway_joined_an_apps_update_reserve_is_refused() {
        let mut server = local_service(false);
        server.local = None;
        let call = |name: &str, args: Value| Request {
            id: 1,
            call: name.into(),
            args,
        };
        let update = || call(nexus_workbench::lease::RESERVE_CALL, json!({"for": "update"}));
        server.answer(call("host_status", json!({})), Peer::Gateway).await;
        let refused = server.answer(update(), Peer::Relayed).await;
        assert!(
            matches!(&refused.answer, Answer::Error(e) if e.ends_with("a bot runs on it.")),
            "{:?}",
            refused.answer
        );
        let granted = server.answer(update(), Peer::Gateway).await;
        assert!(matches!(granted.answer, Answer::Ok(_)), "{:?}", granted.answer);
    }

    /// Gateway's own stream hears its role in the hello's answer; an app's stream hears nothing new.
    #[test]
    fn the_hello_answer_tells_gateways_stream_its_role() {
        let info = json!({"version": "test"});
        assert_eq!(Peer::Gateway.hello_answer(&info)["hello"]["role"], "gateway");
        assert_eq!(Peer::Relayed.hello_answer(&info), json!({"hello": {"version": "test"}}));
    }

    /// A server or a cloud machine takes the app's subsession settings; the app's own service refuses them, because it
    /// reads Settings itself.
    #[tokio::test]
    async fn a_server_takes_the_apps_subsession_settings() {
        async fn handed(server: &Server) -> Reply {
            let call = Request {
                id: 1,
                call: nexus_workbench::orchestra::handed_subsessions::SUBSESSIONS_CALL.into(),
                args: json!({"on": true, "watchNoticeLimit": 27, "limits": {"maxStarts": 2, "maxDepth": 3}}),
            };
            server.answer(call, Peer::Relayed).await
        }
        let mut server = local_service(false);
        assert!(
            matches!(handed(&server).await.answer, Answer::Error(_)),
            "the app's service"
        );
        server.local = None;
        assert_eq!(handed(&server).await.answer, Answer::Ok(Value::Null));
        // The host keeps its own limits: `subsession_settings` tests that.
        assert_eq!(server.api.workbench().watch_notice_limit().cap(), Some(27));
    }

    pub(crate) async fn local_hello(server: &Server, peer: Peer, pending: bool) -> Result<(), String> {
        let mcp_field = if pending { "localAccountPendingMcp" } else { "localMcp" };
        let packet = json!({"hello":{
            "token": server.token,
            "protocol": PROTOCOL,
            "signIn": {(mcp_field): {"servers": [], "values": {}}, "accounts": []}
        }});
        let mut input = futures::stream::iter([Ok(Message::text(packet.to_string()))]);
        hello(&mut input, server, peer).await.map(drop)
    }

    /// Only a client that says how the person is signed in is an app: the `nexus` CLI is not.
    #[tokio::test]
    async fn an_app_counts_as_connected_until_it_leaves() {
        let server = local_service(true);
        let greet = async |sign_in: Option<Value>| {
            let mut body = json!({"token": server.token, "protocol": PROTOCOL});
            if let Some(sign_in) = sign_in {
                body["signIn"] = sign_in;
            }
            let packet = json!({ "hello": body }).to_string();
            let mut input = futures::stream::iter([Ok(Message::text(packet))]);
            hello(&mut input, &server, Peer::Local).await.expect("hello")
        };
        let cli = greet(None).await;
        assert!(!server.hub.app_here());
        // An older app's hello, with none of the later fields.
        let older = greet(Some(
            json!({"gateway": "https://gw.test", "token": "nxc_a", "scope": "https://gw.test|acme"}),
        ));
        let older = older.await;
        assert!(server.hub.app_here());
        drop(cli);
        assert!(server.hub.app_here());
        drop(older);
        assert!(!server.hub.app_here());
    }

    /// A phone and Gateway's own stream answer no note write. While only they are connected, the note waits on the cloud
    /// machine, as with no client at all. Desktop still gets it.
    #[tokio::test]
    async fn a_note_waits_while_only_a_phone_and_gateway_are_connected() {
        use nexus_workbench::secret_files::ACTIVE_FEATURE;
        let server = local_service(false);
        let dir = tempfile::tempdir().expect("a folder");
        let signed_in: crate::app_relay::Current = Arc::new(|| ("gw|acme".into(), "me".into()));
        let relay = crate::app_relay::AppRelay::bind(server.hub.clone(), signed_in).expect("relay");
        relay.keep_memory(Arc::new(crate::memory_queue::MemoryQueue::new(
            dir.path().join("memory-queue.json"),
            dir.path().join("memory-copy"),
            Arc::new(|_: &str| None),
        )));
        let token = relay.grant("t1", "gw|acme", "ns_1", "me");
        let write = |text: &'static str| {
            let (address, token) = (relay.address(), token.clone());
            nexus_task::spawn_blocking(move || {
                nexus_workbench::memory::relay_write(&address, &token, "remember", &json!({ "text": text }))
            })
        };
        let greet = async |peer: Peer, features: Value| {
            let packet = json!({"hello": {"token": "", "protocol": PROTOCOL, "clientFeatures": features}});
            let mut input = futures::stream::iter([Ok(Message::text(packet.to_string()))]);
            hello(&mut input, &server, peer).await.expect("hello")
        };

        let mut phone = greet(Peer::Relayed, json!([])).await;
        let _gateway = greet(Peer::Gateway, json!([RAW_FEATURE])).await;
        let kept = write("Waits").await.expect("answered");
        assert_ne!(kept["isError"], true, "{kept}");
        assert!(kept.to_string().contains("Kept on this machine"), "{kept}");
        assert!(phone.pushes.try_recv().is_err(), "the phone is not asked");

        let mut desktop = greet(Peer::Relayed, json!([ACTIVE_FEATURE])).await;
        let saved = write("Goes");
        let push = desktop.pushes.recv().await.expect("the call");
        let push: Value = serde_json::from_str(&push).expect("json");
        assert_eq!(push["event"], nexus_workbench::app_socket::CALL_EVENT);
        let result = json!({"content": [{"type": "text", "text": "saved"}], "isError": false});
        relay
            .answered(&json!({"id": push["payload"]["id"], "reply": {"jsonrpc": "2.0", "id": 1, "result": result}}))
            .expect("answered");
        assert_eq!(saved.await.expect("answered"), result);
        // Desktop leaves, and the phone stays.
        drop(desktop);
        let kept = write("Waits too").await.expect("answered");
        assert!(kept.to_string().contains("Kept on this machine"), "{kept}");
    }

    #[tokio::test]
    async fn secret_controls_follow_the_authenticated_window_across_sign_in() {
        tokio::time::timeout(std::time::Duration::from_secs(10), check_secret_windows())
            .await
            .expect("service answered");
    }

    async fn check_secret_windows() {
        use crate::app_relay::{AppRelay, AppTools, FileLocation};
        use nexus_workbench::secret_files::{ACTIVE_FEATURE, CHANGED, REVOKE, SNAPSHOT, VALUE_FIELD};
        let mut server = local_service(true);
        let host = server.local.as_ref().expect("local");
        let weak = Arc::downgrade(host);
        let relay = AppRelay::bind(
            server.hub.clone(),
            Arc::new(move || weak.upgrade().expect("host").signed_in()),
        )
        .expect("relay");
        host.set_app_tools(AppTools::new("fixture".into(), relay.clone()));
        let dir = tempfile::tempdir().expect("store");
        crate::configure_secret_files(
            FileLocation::Desktop(dir.path().into()),
            Some(&relay),
            &mut server.info.features,
        );
        let server = Arc::new(server);
        let (_stop, stopped) = watch::channel(false);
        let connect = |auth: Value| {
            let (client, stream) = tokio::io::duplex(65536);
            nexus_task::spawn(connection(stream, server.clone(), stopped.clone()));
            let token = server.token.clone();
            async move {
                let (socket, info, pushes) = nexus_remote::client::open(Box::new(client), &token, Some(&auth))
                    .await
                    .expect("connected");
                assert!(info.features.iter().any(|feature| feature == ACTIVE_FEATURE));
                (socket, pushes)
            }
        };
        let (a, mut events) = connect(json!({"localMcp":{"servers":[],"values":{}},"accounts":[]})).await;
        assert!(a.call(SNAPSHOT, Value::Null).await.is_err());
        let org = |id: &str| json!({"gateway":"https://gateway.invalid","scope":format!("gw|{id}"),"token":id});
        a.call("host_sign_in", org("first")).await.expect("sign in");
        relay.deliver(
            "thread",
            "run",
            json!({"id":1,VALUE_FIELD:{"name":"key","value":"private-fixture"}}),
        );
        let rows = a.call(SNAPSHOT, Value::Null).await.expect("snapshot");
        assert_eq!(rows[0]["name"], "key");
        assert!(!rows.to_string().contains("private-fixture"));
        // The Electron app hands the service its sign-in by another call, so its hello has none.
        let (client, stream) = tokio::io::duplex(65536);
        nexus_task::spawn(connection(stream, server.clone(), stopped.clone()));
        let (plain, _, _plain_events) = nexus_remote::client::open(Box::new(client), &server.token, None)
            .await
            .expect("connected");
        let own = plain.call(SNAPSHOT, Value::Null).await.expect("the service's own");
        assert_eq!(own[0]["id"], rows[0]["id"]);
        let (b, _other_events) = connect(org("first")).await;
        b.call(REVOKE, json!({"thread":"thread","ids":[rows[0]["id"]]}))
            .await
            .expect("revoke");
        assert_eq!(a.call(SNAPSHOT, Value::Null).await.expect("removed"), json!([]));
        assert!(
            std::iter::from_fn(|| events.try_recv().ok())
                .any(|event| event.event == CHANGED && event.payload.is_null())
        );
        b.call("host_sign_in", org("second")).await.expect("switch");
        assert!(a.call(SNAPSHOT, Value::Null).await.is_err());
        assert_eq!(b.call(SNAPSHOT, Value::Null).await.expect("new account"), json!([]));
        assert!(relayed_refusal(true, false, REVOKE).is_some());
        assert!(relayed_refusal(true, false, SNAPSHOT).is_some());
        assert!(relayed_refusal(true, true, SNAPSHOT).is_none());
    }

    #[tokio::test]
    async fn local_secret_requests_only_reach_connections_that_negotiated_service_files() {
        use crate::app_relay::{AppRelay, FileLocation};
        use nexus_workbench::app_socket::{self, CALL_EVENT, Relayed};
        use nexus_workbench::mcp_servers::{REPLY_WAIT, SECRET_TOOLS};
        use nexus_workbench::secret_files;

        let server = local_service(true);
        let temp = tempfile::tempdir().expect("store");
        let relay = AppRelay::bind(server.hub.clone(), Arc::new(|| ("scope".into(), "me".into()))).expect("app relay");
        relay.write_secrets_in(FileLocation::Desktop(temp.path().join("files")));
        let connect = |compatible: bool| {
            let mut session = json!({"localMcp":{"servers":[], "values":{}}, "accounts":[]});
            if compatible {
                session["clientFeatures"] = json!([secret_files::SERVICE_FEATURE]);
            }
            let packet = json!({"hello":{"token":server.token,"protocol":PROTOCOL,"signIn":session}});
            let server = &server;
            async move {
                let mut input = futures::stream::iter([Ok(Message::text(packet.to_string()))]);
                hello(&mut input, server, Peer::Local)
                    .await
                    .expect("local hello")
                    .pushes
            }
        };
        let ask = || {
            let address = relay.address();
            let token = relay.grant("thread", "scope", "run", "me");
            nexus_task::spawn_blocking(move || {
                let input = json!({"token":token,"tools":SECRET_TOOLS,"message":{"jsonrpc":"2.0","id":1}});
                let reply = app_socket::relay(&address, &input, REPLY_WAIT).expect("reply");
                serde_json::from_str::<Value>(&reply).expect("JSON reply")
            })
        };

        let mut old = connect(false).await;
        for _ in 0..2 {
            let refused = tokio::time::timeout(Duration::from_secs(2), ask())
                .await
                .expect("immediate refusal")
                .expect("caller");
            assert_eq!(refused["result"]["isError"], true);
            assert!(refused.to_string().contains("update Nexus Desktop"));
            assert!(old.is_empty());
            let mut current = connect(true).await;
            assert_eq!(server.hub.clients(), 2);
            let caller = ask();
            let push = tokio::time::timeout(Duration::from_secs(2), current.recv())
                .await
                .expect("request timeout")
                .expect("request");
            let event: Value = serde_json::from_str(&push).expect("push JSON");
            let call = Relayed::from_payload(&event["payload"]).expect("call");
            assert!(old.is_empty());
            relay
                .answered(&call.reply(json!({"id":1,secret_files::VALUE_FIELD:{"name":"test","value":"fixture"}})))
                .expect("answer");
            let reply = caller.await.expect("caller");
            assert_eq!(reply["result"]["isError"], false);
            assert!(!reply.to_string().contains("fixture"));
            for queue in [&mut old, &mut current] {
                let event: Value = serde_json::from_str(&queue.try_recv().expect("invalidation")).expect("event");
                assert_eq!(event, json!({"event":secret_files::CHANGED,"payload":null}));
            }
            server.hub.push(CALL_EVENT, &json!({"tools":"ordinary"}));
            assert_eq!(
                old.try_recv().expect("legacy app call"),
                current.try_recv().expect("current app call")
            );
            drop(current);
            assert_eq!(server.hub.clients(), 1);
        }
        relay.end_run("run");
        assert!(
            temp.path()
                .join("files/thread")
                .read_dir()
                .expect("session")
                .next()
                .is_none()
        );
    }

    #[tokio::test]
    async fn desktop_and_ssh_handoffs_supply_opencode_read_permissions() {
        use nexus_workbench::Host as _;

        let mut server = local_service(true);
        let host = server.local.as_ref().expect("the desktop service").clone();
        let relay = crate::app_relay::AppRelay::bind(server.hub.clone(), Arc::new(|| (String::new(), String::new())))
            .expect("tools socket");
        host.set_app_tools(crate::app_relay::AppTools::new("fixture".into(), relay));

        let mcp = json!({"servers": [], "values": {}, "opencodeAllowMcpReads": true});
        let packet = json!({"hello":{
            "token": server.token,
            "protocol": PROTOCOL,
            "signIn": {"localMcp": mcp, "accounts": []}
        }});
        let mut input = futures::stream::iter([Ok(Message::text(packet.to_string()))]);
        hello(&mut input, &server, Peer::Local).await.expect("signed-out hello");
        assert!(host.opencode_allow_mcp_reads());
        local_hello(&server, Peer::Local, false)
            .await
            .expect("older signed-out hello");
        assert!(!host.opencode_allow_mcp_reads());

        let sign_in = serde_json::from_value(json!({
            "gateway": "https://gateway.invalid", "token": "fixture", "scope": "gw|org", "mcp": mcp
        }))
        .expect("signed-in hello");
        server.sign_in(&sign_in).expect("service sign-in");
        assert!(host.opencode_allow_mcp_reads());

        server.local = None;
        for allow in [false, true] {
            let reply = server
                .answer(
                    Request {
                        id: 1,
                        call: nexus_workbench::mcp_servers::SERVICE_CALL.into(),
                        args: json!({"opencodeAllowMcpReads": allow}),
                    },
                    Peer::Local,
                )
                .await;
            assert_eq!(reply.answer, Answer::Ok(Value::Null));
            assert_eq!(host.opencode_allow_mcp_reads(), allow);
        }
    }

    #[tokio::test]
    async fn local_hello_requires_a_local_peer_the_flag_and_a_signed_out_service() {
        nexus_client::install_tls();
        let server = local_service(true);
        let refused = Err("This Nexus host cannot start a session without a sign-in.".into());
        assert_eq!(local_hello(&server, Peer::Local, false).await, Ok(()));
        assert_eq!(local_hello(&server, Peer::Relayed, false).await, refused);
        assert_eq!(local_hello(&local_service(false), Peer::Local, false).await, refused);
        let host = server.local.as_ref().expect("local host");
        host.sign_in("https://gateway.invalid", "signed-in", "gateway|org");
        assert_eq!(local_hello(&server, Peer::Local, false).await, refused);
        assert_eq!(host.scope(), "gateway|org");
        assert!(host.client().is_some());
    }

    #[tokio::test]
    async fn pending_account_hello_requires_a_local_peer_and_keeps_saved_providers_locked() {
        use nexus_workbench::Host as _;

        let server = local_service(true);
        let host = server.local.as_ref().expect("the desktop service");
        assert!(local_hello(&server, Peer::Relayed, true).await.is_err());
        assert!(local_hello(&local_service(false), Peer::Local, true).await.is_err());
        assert_eq!(local_hello(&server, Peer::Local, true).await, Ok(()));
        assert_eq!(host.scope(), "|");
        assert!(host.client().is_none());
        assert_eq!(
            host.while_saved_provider_allowed(&mut || panic!("saved provider is locked"))
                .expect_err("a locked host refuses the saved provider"),
            nexus_workbench::provider::saved_provider_refusal(true)
        );
        assert_eq!(local_hello(&server, Peer::Local, false).await, Ok(()));
        assert!(host.while_saved_provider_allowed(&mut || {}).is_ok());
    }

    #[tokio::test]
    async fn signed_out_service_refuses_requests_from_an_already_relayed_peer() {
        let server = local_service(true);
        let request = Request {
            id: 7,
            call: "host_status".into(),
            args: json!({}),
        };
        assert_eq!(
            server.answer(request.clone(), Peer::Relayed).await,
            Reply {
                id: request.id,
                answer: Answer::Error("Only the desktop app can use the signed-out service.".into()),
            }
        );
        assert!(matches!(
            server.answer(request, Peer::Local).await.answer,
            Answer::Ok(_)
        ));
    }

    #[tokio::test]
    async fn service_sign_in_refuses_the_local_scope_and_a_missing_tools_relay() {
        let server = local_service(true);
        let mut body: SignInBody = serde_json::from_value(json!({
            "gateway": "https://gateway.invalid", "token": "t", "scope": "|"
        }))
        .expect("sign-in");
        assert_eq!(
            server.sign_in(&body),
            Err("Choose a Nexus organization to sign in to.".into())
        );
        let host = server.local.as_ref().expect("local host");
        host.set_app_tools(crate::app_relay::AppTools::with_relay(PathBuf::from("launcher"), None));
        body.scope = "gateway|org".into();
        assert_eq!(
            server.sign_in(&body),
            Err(
                "The background service could not open its tools socket. Restart the service before signing in.".into()
            )
        );
        assert_eq!(host.scope(), "|");
        assert!(host.client().is_none());
    }

    /// The app's wire form of its plan accounts, in the sign-in and in `host_accounts`.
    #[test]
    fn plan_accounts_read_as_the_app_sends_them() {
        use nexus_workbench::accounts::Choice;
        use nexus_workbench::event::SessionAgent;
        let sent = json!([
            { "agent": "claude", "account": "a_1", "rotate": false },
            { "agent": "codex", "account": null, "rotate": true },
        ]);
        assert_eq!(
            parse_choices(sent.clone()),
            Ok(vec![
                Choice {
                    agent: SessionAgent::Claude,
                    account: Some("a_1".into()),
                    rotate: false,
                    skip: Vec::new(),
                },
                Choice {
                    agent: SessionAgent::Codex,
                    account: None,
                    rotate: true,
                    skip: Vec::new(),
                },
            ])
        );
        let body: SignInBody = serde_json::from_value(json!({
            "gateway": "https://gw", "token": "t", "scope": "s", "accounts": sent,
        }))
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(body.accounts.map(|choices| choices.len()), Some(2));
        // An older app sends none: the service keeps what it had.
        let older: SignInBody = serde_json::from_value(json!({ "gateway": "https://gw", "token": "t", "scope": "s" }))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(older.accounts, None);
        assert_eq!(older.branch_prefix, None);
        assert!(parse_choices(json!({ "agent": "claude" })).is_err());
    }

    /// `idleSince` is the host's start until a turn runs, null while one does, and the moment the last one ended after.
    #[test]
    fn idle_since_follows_the_turns() {
        let mut activity = Activity::new(100);
        assert_eq!(activity.idle_since(0, 150), Some(100));
        activity.seen("a", ThreadStatus::Running, 200);
        activity.seen("b", ThreadStatus::Approval, 210);
        assert_eq!(activity.idle_since(2, 220), None);
        activity.seen("a", ThreadStatus::Idle, 300);
        // One still runs.
        assert_eq!(activity.idle_since(1, 310), None);
        activity.seen("b", ThreadStatus::Idle, 400);
        assert_eq!(activity.idle_since(0, 450), Some(400));
        // Later looks do not move it.
        assert_eq!(activity.idle_since(0, 900), Some(400));
        // A session that went away while busy, with no update: its turn ended when the host noticed.
        activity.seen("c", ThreadStatus::Starting, 1000);
        assert_eq!(activity.idle_since(0, 1200), Some(1200));
        // An update for a session never seen busy is not a turn ending.
        activity.seen("d", ThreadStatus::Error, 1300);
        assert_eq!(activity.idle_since(0, 1400), Some(1200));
    }

    /// Gateway sleeps an idle machine by its last report. A turn that starts after an idle report asks for the next
    /// one at once; while the last report said busy, nothing more is asked.
    #[test]
    fn a_turn_after_an_idle_report_is_reported_at_once() {
        let mut activity = Activity::new(100);
        assert!(activity.seen("a", ThreadStatus::Running, 200));
        activity.reported_busy = true;
        assert!(!activity.seen("a", ThreadStatus::Approval, 300));
        assert!(!activity.seen("a", ThreadStatus::Idle, 400));
        activity.reported_busy = false;
        assert!(activity.seen("b", ThreadStatus::Starting, 500));
    }

    /// The heartbeat's idle clock follows the machine's lease past the turns that working sessions show: work left
    /// running, the machine's setup, the person's shells, a message on its way to an agent with no turn yet, and a
    /// question to the person until its answer wait runs out. A keep-awake hold is reported on its own.
    #[test]
    fn only_work_no_working_session_shows_counts_past_the_turns() {
        use nexus_workbench::lease::{Claim, Work};
        const NOW: i64 = 1_000_000;
        let lease = |claims: Vec<Claim>| Lease::of(claims, NOW);
        // With no settings from Gateway (an older one), as before them.
        let held_past_turns = |lease: &Lease, turning: &HashSet<&str>| {
            super::held_past_turns(&running::running(lease, None, None, &|_| String::new()), turning)
        };
        let turning: HashSet<&str> = ["a"].into_iter().collect();
        assert!(!held_past_turns(&lease(vec![]), &turning));
        assert!(!held_past_turns(&lease(vec![Claim::new("a", Work::Turn)]), &turning));
        // A turn the session's status does not show yet (a message lined up while it reads idle).
        assert!(held_past_turns(&lease(vec![Claim::new("b", Work::Turn)]), &turning));
        for work in [Work::Command, Work::Watch, Work::Subagent, Work::Wakeup, Work::Shell] {
            assert!(
                held_past_turns(&lease(vec![Claim::new("a", work)]), &turning),
                "{work:?}"
            );
        }
        for work in [Work::Setup, Work::Starting] {
            assert!(held_past_turns(&lease(vec![Claim::new("", work)]), &HashSet::new()));
        }
        let asking = Claim::new("b", Work::Approval);
        assert!(held_past_turns(&lease(vec![asking.clone().until(NOW + 1)]), &turning));
        assert!(
            !held_past_turns(&lease(vec![asking.until(NOW)]), &turning),
            "the answer wait ran out"
        );
        let hold = Claim::new("", Work::KeepAwake).until(NOW + 60_000);
        let held = lease(vec![hold]);
        assert!(!held_past_turns(&held, &HashSet::new()));
        assert_eq!(held.held_until(), Some(NOW + 60_000));
    }

    /// The machine limit's clock runs while work holds the machine without a break, and starts again after a break.
    #[test]
    fn the_held_clock_runs_without_a_break_only() {
        let mut activity = Activity::new(100);
        assert_eq!(activity.held(false, 200), None);
        assert_eq!(activity.held(true, 300), Some(300));
        assert_eq!(activity.held(true, 900), Some(300));
        assert_eq!(activity.held(false, 1_000), None);
        assert_eq!(activity.held(true, 1_100), Some(1_100));
    }

    /// A sub-agent or a command left running after the turn keeps the machine up; its idle time starts when it ends.
    #[test]
    fn background_work_keeps_the_agent_busy_until_it_ends() {
        let mut activity = Activity::new(100);
        activity.seen("a", ThreadStatus::Running, 200);
        activity.seen("a", ThreadStatus::Idle, 300);
        assert_eq!(activity.agent_idle_since(0, true, 350), None);
        assert_eq!(activity.agent_idle_since(0, true, 900), None);
        assert_eq!(activity.agent_idle_since(0, false, 1_000), Some(1_000));
        assert_eq!(activity.agent_idle_since(0, false, 1_100), Some(1_000));
    }

    /// A question past its answer wait reads as idle. A turn that ends right after the answer, with no update that it
    /// ran again, still starts the idle time at its end.
    #[test]
    fn a_turn_that_ends_right_after_a_late_answer_starts_the_idle_time() {
        let mut activity = Activity::new(100);
        activity.seen("a", ThreadStatus::Approval, 200);
        assert_eq!(activity.agent_idle_since(0, false, 300), Some(300));
        activity.seen("a", ThreadStatus::Idle, 900);
        assert_eq!(activity.agent_idle_since(0, false, 1_000), Some(900));
    }

    /// Only the person's calls move `interactedAt`; the app's own background reads do not.
    #[test]
    fn background_reads_are_not_interaction() {
        let hub = Hub::new();
        assert_eq!(hub.interacted_at(), None);
        hub.interacted(500);
        assert_eq!(hub.interacted_at(), Some(500));
    }

    #[tokio::test(start_paused = true)]
    async fn a_write_nobody_reads_fails_after_the_limit() {
        let (near, _far) = tokio::io::duplex(64);
        let mut stream = WriteDeadline::new(near, Duration::from_secs(30));
        let started = tokio::time::Instant::now();
        let written = stream.write_all(&[7; 1024]).await;
        assert_eq!(written.map_err(|e| e.kind()), Err(io::ErrorKind::TimedOut));
        assert_eq!(started.elapsed(), Duration::from_secs(30));
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_reader_that_keeps_taking_bytes_is_kept() {
        let (near, mut far) = tokio::io::duplex(64);
        let mut stream = WriteDeadline::new(near, Duration::from_secs(30));
        // 64 bytes every 20 s: the whole write takes far longer than the limit, but no wait is longer than it.
        let reader = nexus_task::spawn(async move {
            let mut got = 0;
            let mut chunk = [0; 64];
            while got < 1024 {
                tokio::time::sleep(Duration::from_secs(20)).await;
                got += far.read(&mut chunk).await.unwrap_or(0);
            }
            got
        });
        let started = tokio::time::Instant::now();
        assert!(stream.write_all(&[7; 1024]).await.is_ok());
        assert!(started.elapsed() > Duration::from_secs(30));
        assert_eq!(reader.await.ok(), Some(1024));
    }
}
