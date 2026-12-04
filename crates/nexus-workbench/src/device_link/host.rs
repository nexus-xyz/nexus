//! The link host of one computer: the Gateway host connection, the direct listener, the attached runs' socket, and the
//! phones linked now. It holds the computer's lock while it runs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_link::auth::{self, Binding};
use nexus_link::channel::{self, Opened, Responder, Signer, Socket, Verifier};
use nexus_link::local::Hub;
use nexus_link::message::Message;
use serde_json::Value;
use tokio::sync::{Notify, mpsc, watch};

use crate::Workbench;
use crate::computer::Info;
use crate::session_sync::control_loop::Performer;
use crate::session_sync::{Backend, LinkAccess};

/// How often the host reads who it is now: local reads and the cached directory, no Gateway call.
const REFRESH: Duration = Duration::from_secs(5);
/// A wall clock that moves this much more than the monotonic one between two looks: the computer slept.
const SLEPT: Duration = Duration::from_secs(60);

/// What answers the phone on this computer.
pub(crate) trait Computer: Send + Sync + 'static {
    fn workbench(&self) -> &Workbench;
    /// The computer's id, name and generation.
    fn info(&self) -> BoxFuture<'_, Option<Info>>;
    /// Answers a computer request's body from `phone`: the reply JSON.
    fn request<'a>(&'a self, phone: &'a str, body: Value) -> BoxFuture<'a, Value>;
    /// What runs a command on this computer's own threads.
    fn performer(&self) -> Arc<dyn Performer>;
    /// The capabilities `hello` names.
    fn capabilities(&self) -> Vec<String>;
    /// Reads the mailbox's waiting commands once and runs them: at start, on wake and on each host (re)connect.
    fn drain(&self) -> BoxFuture<'_, ()>;
    /// Once the host holds the lock, before it serves.
    fn started(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// Who the computer is now.
#[derive(Clone)]
pub(super) struct State {
    pub backend: Arc<dyn Backend>,
    pub access: LinkAccess,
    pub device: String,
    pub info: Info,
    /// Remote control is on and the content policy allows it.
    pub enabled: bool,
}

pub(crate) struct Host {
    pub(super) computer: Arc<dyn Computer>,
    pub(super) hub: Arc<Hub>,
    pub(super) peers: Mutex<HashMap<u64, mpsc::Sender<Message>>>,
    next: AtomicU64,
    state: Mutex<Option<State>>,
    pub(super) urls: watch::Receiver<Vec<String>>,
    urls_sender: watch::Sender<Vec<String>>,
    drain: Notify,
}

impl Host {
    pub(crate) fn new(computer: Arc<dyn Computer>) -> Arc<Host> {
        let (urls_sender, urls) = watch::channel(Vec::new());
        Arc::new(Host {
            computer,
            hub: Arc::new(Hub::default()),
            peers: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            state: Mutex::new(None),
            urls,
            urls_sender,
            drain: Notify::new(),
        })
    }

    pub(super) fn state(&self) -> Option<State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub(super) fn next_peer(&self) -> u64 {
        self.next.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Who the computer is now, from local reads and the cached directory.
    async fn read_state(&self) -> Option<State> {
        let wb = self.computer.workbench();
        let backend = wb.inner.host.session_sync()?;
        if !wb.persistent() || !backend.supports_control() || !wb.sync_current(backend.as_ref()) {
            return None;
        }
        let access = backend.link_access()?;
        let device = tokio::time::timeout(Duration::from_secs(10), backend.link_device())
            .await
            .ok()?
            .ok()?;
        let info = self.computer.info().await?;
        let (identity, trust) = (backend.identity(), backend.device_trust());
        let switch = wb.store().control_enabled_in(identity, trust).unwrap_or(false);
        let enabled = switch && wb.control_policy_allows(backend.as_ref()).await;
        Some(State {
            backend,
            access,
            device,
            info,
            enabled,
        })
    }

    /// The identity the link offers a phone now. None while this computer takes no phone.
    pub(super) fn responder(&self) -> Option<Responder> {
        let state = self.state().filter(|state| state.enabled)?;
        let backend = state.backend.clone();
        let sign: Signer = Arc::new(move |message: &[u8]| backend.link_sign(message).unwrap_or([0; 64]));
        Some(Responder {
            binding: Binding {
                gateway_origin: auth::origin(&state.access.gateway),
                tenant_id: state.access.tenant_id,
                person_id: state.access.person_id,
                computer_id: state.info.computer_id,
            },
            device: state.device,
            sign,
        })
    }

    /// Runs the host until `stop`. The caller holds the computer's lock in `dir`.
    pub(crate) async fn run(self: Arc<Self>, dir: PathBuf, mut stop: watch::Receiver<bool>) {
        self.state_once().await;
        self.computer.started().await;
        let refresh = async {
            loop {
                tokio::time::sleep(REFRESH).await;
                self.state_once().await;
            }
        };
        let gateway = nexus_link::gateway::run(
            Arc::new(GatewayLeg(self.clone())),
            stop.clone(),
            nexus_link::gateway::Waits::default(),
        );
        let direct = self.clone().direct(stop.clone());
        let hub = self.clone().serve_hub(dir, stop.clone());
        let drains = async {
            // Once at start, then on wake and on each host connection.
            self.drain.notify_one();
            loop {
                self.drain.notified().await;
                if !self.computer.workbench().legacy_mailbox() {
                    self.computer.drain().await;
                }
            }
        };
        let wakes = async {
            loop {
                if slept_through(REFRESH * 6).await {
                    self.drain.notify_one();
                }
            }
        };
        tokio::select! {
            _ = stop.wait_for(|stopped| *stopped) => {}
            () = refresh => {}
            () = gateway => {}
            () = direct => {}
            () = hub => {}
            () = drains => {}
            () = wakes => {}
        }
        // Dropping the outboxes closes every link.
        self.peers.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }

    async fn state_once(&self) {
        let next = self.read_state().await;
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let changed = match (state.as_ref(), next.as_ref()) {
            (Some(before), Some(after)) => {
                before.backend.identity() != after.backend.identity() || (before.enabled && !after.enabled)
            }
            (Some(_), None) => true,
            _ => false,
        };
        *state = next;
        drop(state);
        if changed {
            // Another account, or Remote control turned off: no phone stays linked.
            self.peers.lock().unwrap_or_else(|p| p.into_inner()).clear();
        }
    }

    async fn direct(self: Arc<Self>, stop: watch::Receiver<bool>) {
        let wb = self.computer.workbench().clone();
        let stored = wb
            .store()
            .link_setting(super::PORT_KEY)
            .ok()
            .flatten()
            .and_then(|port| port.parse::<u16>().ok());
        let port = match stored {
            Some(port) => port,
            None => {
                let port = nexus_link::direct::random_port();
                let _ = wb.store().set_link_setting(super::PORT_KEY, &port.to_string());
                port
            }
        };
        let chosen_wb = wb.clone();
        let chosen: Arc<dyn Fn(u16) + Send + Sync> = Arc::new(move |port: u16| {
            let _ = chosen_wb.store().set_link_setting(super::PORT_KEY, &port.to_string());
        });
        nexus_link::direct::run(
            Arc::new(DirectLeg(self.clone())),
            port,
            chosen,
            self.urls_sender.clone(),
            stop,
        )
        .await;
    }

    #[cfg(unix)]
    async fn serve_hub(self: Arc<Self>, dir: PathBuf, stop: watch::Receiver<bool>) {
        let host = self.clone();
        let reply: Arc<dyn Fn(u64, Message) + Send + Sync> = Arc::new(move |peer, message| {
            let outbox = host.peers.lock().unwrap_or_else(|p| p.into_inner()).get(&peer).cloned();
            if let Some(outbox) = outbox {
                let _ = outbox.try_send(message);
            }
        });
        if let Err(error) = self.hub.clone().serve(&dir, reply, stop).await {
            eprintln!("nexus-workbench: device link: other runs cannot attach: {error}");
        }
        std::future::pending::<()>().await;
    }

    #[cfg(not(unix))]
    async fn serve_hub(self: Arc<Self>, _dir: PathBuf, _stop: watch::Receiver<bool>) {
        std::future::pending::<()>().await;
    }

    /// Runs the link's handshake on a socket, then serves the phone.
    pub(super) async fn accept<S: Socket>(self: Arc<Self>, socket: S) {
        let Some(responder) = self.responder() else {
            return;
        };
        let verifier = PhoneCheck(self.clone());
        if let Ok(opened) = channel::accept(socket, &responder, &verifier).await {
            self.serve_peer(opened).await;
        }
    }
}

/// Waits about `every`, and says whether the wall clock moved a minute more than the monotonic one: a sleep.
async fn slept_through(every: Duration) -> bool {
    let (wall, monotonic) = (std::time::SystemTime::now(), std::time::Instant::now());
    tokio::time::sleep(every).await;
    let walled = std::time::SystemTime::now().duration_since(wall).unwrap_or_default();
    walled.saturating_sub(monotonic.elapsed()) >= SLEPT
}

/// Whether a phone may link: one of the person's verified holders that this computer lets control it.
struct PhoneCheck(Arc<Host>);

impl Verifier for PhoneCheck {
    fn phone<'a>(&'a self, device: &'a str) -> BoxFuture<'a, Option<[u8; 32]>> {
        Box::pin(async move { self.0.phone_key(device).await })
    }
}

impl Host {
    /// The phone's signing key when it may control this computer now.
    pub(super) async fn phone_key(&self, device: &str) -> Option<[u8; 32]> {
        let state = self.state().filter(|state| state.enabled)?;
        let key = state.backend.link_phone(device).await?;
        let (identity, trust) = (state.backend.identity(), state.backend.device_trust());
        let allowed = self
            .computer
            .workbench()
            .store()
            .control_allows_in(identity, trust, device)
            .unwrap_or(false);
        allowed.then_some(key)
    }
}

/// The Gateway host connection's view of the host.
struct GatewayLeg(Arc<Host>);

impl nexus_link::gateway::Host for GatewayLeg {
    fn target(&self) -> Option<nexus_link::gateway::Target> {
        let state = self.0.state().filter(|state| state.enabled)?;
        Some(nexus_link::gateway::Target {
            gateway: state.access.gateway,
            computer_id: state.info.computer_id,
            device_id: state.device,
            token: state.access.token,
            client: state.access.client,
        })
    }

    fn now_ms(&self) -> i64 {
        self.0
            .state()
            .map(|state| state.backend.control_now())
            .unwrap_or_else(crate::now_ms)
    }

    fn sign(&self, message: &str) -> [u8; 64] {
        self.0
            .state()
            .and_then(|state| state.backend.link_sign(message.as_bytes()))
            .unwrap_or([0; 64])
    }

    fn connected(&self, up: bool) {
        if up {
            self.0.drain.notify_one();
        }
    }

    fn stream(&self, socket: nexus_link::dial::Socket, _device: Option<String>) {
        tokio::spawn(self.0.clone().accept(socket));
    }
}

/// The direct listener's view of the host.
struct DirectLeg(Arc<Host>);

impl nexus_link::direct::Direct for DirectLeg {
    fn responder(&self) -> Option<Responder> {
        self.0.responder()
    }

    fn verifier(&self) -> Arc<dyn Verifier> {
        Arc::new(PhoneCheck(self.0.clone()))
    }

    fn linked(&self, opened: Opened, _from: std::net::SocketAddr) {
        tokio::spawn(self.0.clone().serve_peer(opened));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_short_wait_is_no_sleep() {
        assert!(!slept_through(Duration::from_millis(5)).await);
    }
}
