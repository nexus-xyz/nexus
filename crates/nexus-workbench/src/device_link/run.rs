//! Who runs the link host: a computer that answers requests ([`Api::run_device_link_until_shutdown`]), or a single
//! `nexus claude` / `nexus codex` run ([`Workbench::run_thread_link`]) that attaches to its computer's host, or hosts
//! the link itself when none runs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_link::message::{CommandState, Message};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::host::{Computer, Host};
use crate::Workbench;
use crate::api::Api;
use crate::computer::Info;
use crate::session_sync::Backend;
use crate::session_sync::control::OwnedDesktop;
use crate::session_sync::control_loop::Performer;

/// How long a process that is not the host waits before it tries again.
const AGAIN: Duration = Duration::from_secs(5);
/// The capabilities a computer that answers requests offers, as its signed presence names them.
const CAPABILITIES: [&str; 4] = ["changes", "projects", "settings", "start"];

/// A computer that answers requests: the desktop app, its service, `nexus-host`, `nexus devices serve`.
struct Answering(Api);

impl Computer for Answering {
    fn workbench(&self) -> &Workbench {
        self.0.workbench()
    }

    fn info(&self) -> BoxFuture<'_, Option<Info>> {
        Box::pin(async move { self.0.computer_info().await.ok() })
    }

    fn request<'a>(&'a self, phone: &'a str, body: Value) -> BoxFuture<'a, Value> {
        Box::pin(self.0.link_request(phone, body))
    }

    fn performer(&self) -> Arc<dyn Performer> {
        Arc::new(OwnedDesktop(self.0.workbench().clone()))
    }

    fn capabilities(&self) -> Vec<String> {
        CAPABILITIES.iter().map(|capability| capability.to_string()).collect()
    }

    fn drain(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.0.workbench().control_desktop_commands_once())
    }
}

impl Api {
    /// Hosts this computer's device link until the workbench shuts down, while this process holds the computer's lock.
    /// Another process that holds it (the desktop app beside its service) leaves this one waiting.
    pub async fn run_device_link_until_shutdown(&self) {
        let wb = self.workbench().clone();
        let Some(dir) = wb.link_dir() else { return };
        let stop = wb.inner.session_sync_stop.subscribe();
        loop {
            if *stop.borrow() {
                return;
            }
            if let Ok(Some(lock)) = nexus_link::local::try_lock(&dir) {
                Host::new(Arc::new(Answering(self.clone())))
                    .run(dir.clone(), stop.clone())
                    .await;
                drop(lock);
                return;
            }
            tokio::select! {
                _ = tokio::time::sleep(AGAIN * 2) => {}
                () = nexus_link::stopped(&stop) => return,
            }
        }
    }
}

/// A `nexus claude` or `nexus codex` run that hosts its computer's link: it answers its own thread, and the other runs
/// attach to it. It starts no session: a request is refused with how to start one.
struct ThreadRun {
    wb: Workbench,
    performer: Arc<dyn Performer>,
    local: String,
    /// The computer's store (`nexus devices serve`'s), for its id and name.
    computer: PathBuf,
}

impl ThreadRun {
    fn backend(&self) -> Option<Arc<dyn Backend>> {
        self.wb
            .inner
            .host
            .session_sync()
            .filter(|backend| self.wb.sync_current(backend.as_ref()))
    }
}

impl Computer for ThreadRun {
    fn workbench(&self) -> &Workbench {
        &self.wb
    }

    fn info(&self) -> BoxFuture<'_, Option<Info>> {
        Box::pin(async move {
            let backend = self.backend()?;
            let identity = backend.identity();
            let store = crate::store::Store::open(&self.computer).ok()?;
            store.computer_info(&identity.scope, &identity.user).ok()
        })
    }

    fn request<'a>(&'a self, _phone: &'a str, _body: Value) -> BoxFuture<'a, Value> {
        Box::pin(async {
            json!({"version": 1, "kind": "computerReply", "result": {"kind": "refused", "code": "unavailable",
                "message": "To start sessions here from your phone, run `nexus devices serve` on this computer."}})
        })
    }

    fn performer(&self) -> Arc<dyn Performer> {
        self.performer.clone()
    }

    fn capabilities(&self) -> Vec<String> {
        Vec::new()
    }

    fn drain(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let Some(backend) = self.backend() else { return };
            let Ok(Some(target)) = self.wb.store().sync_target(&self.local) else {
                return;
            };
            let (identity, trust) = (backend.identity(), backend.device_trust());
            // Bound first: the store's guard is not held across the policy read.
            let switch = self.wb.store().control_enabled_in(identity, trust).unwrap_or(false);
            let on = switch && self.performer.ready() && self.wb.control_policy_allows(backend.as_ref()).await;
            self.wb
                .control_commands_once(backend.as_ref(), on, Some(&target.sync_id), self.performer.as_ref())
                .await;
        })
    }

    /// The computer's signed record, once: Gateway's host route needs the computer listed.
    fn started(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let Some(backend) = self.backend() else { return };
            let Some(info) = self.info().await else { return };
            let (identity, trust) = (backend.identity(), backend.device_trust());
            let on = self.wb.store().control_enabled_in(identity, trust).unwrap_or(false);
            if let Some(transport) = backend.computer() {
                let published = tokio::time::timeout(Duration::from_secs(5), transport.presence(info, on)).await;
                if !matches!(published, Ok(Ok(()))) {
                    eprintln!("nexus-workbench: device link: this computer's record was not published");
                }
            }
        })
    }
}

impl Workbench {
    /// The device link of one CLI run's thread `local`, until `stop`. The run attaches to its computer's link host in
    /// `dir` and answers its own thread's commands and watches there. When no host runs, it takes the host's lock and
    /// hosts the link itself (`computer` is the computer's store). `performer` applies its commands.
    pub async fn run_thread_link(
        &self,
        local: String,
        performer: Arc<dyn Performer>,
        dir: PathBuf,
        computer: PathBuf,
        mut stop: watch::Receiver<bool>,
    ) {
        loop {
            if *stop.borrow() {
                return;
            }
            self.thread_link_once(&local, &performer, &dir, &computer, &mut stop)
                .await;
            tokio::select! {
                _ = tokio::time::sleep(AGAIN) => {}
                () = nexus_link::stopped(&stop) => return,
            }
        }
    }

    async fn thread_link_once(
        &self,
        local: &str,
        performer: &Arc<dyn Performer>,
        dir: &std::path::Path,
        computer: &std::path::Path,
        stop: &mut watch::Receiver<bool>,
    ) {
        let Some(backend) = self.inner.host.session_sync() else {
            return;
        };
        let Ok(Some(target)) = self.store().sync_target(local) else {
            return;
        };
        if target.identity != *backend.identity() || target.confirmed == 0 || !self.sync_current(backend.as_ref()) {
            return;
        }
        #[cfg(unix)]
        if let Ok(attachment) = nexus_link::local::attach(dir, vec![target.sync_id.clone()]).await {
            return self
                .serve_attachment(attachment, backend, local, &target.sync_id, performer, stop)
                .await;
        }
        if let Ok(Some(lock)) = nexus_link::local::try_lock(dir) {
            let run = ThreadRun {
                wb: self.clone(),
                performer: performer.clone(),
                local: local.to_string(),
                computer: computer.to_path_buf(),
            };
            Host::new(Arc::new(run)).run(dir.to_path_buf(), stop.clone()).await;
            drop(lock);
        }
    }

    /// Answers what the host hands this run, until the host goes or `stop`.
    #[cfg(unix)]
    async fn serve_attachment(
        &self,
        mut attachment: nexus_link::local::Attachment,
        backend: Arc<dyn Backend>,
        local: &str,
        thread: &str,
        performer: &Arc<dyn Performer>,
        stop: &mut watch::Receiver<bool>,
    ) {
        let replier = attachment.replier();
        let mut watches: HashMap<u64, tokio::task::AbortHandle> = HashMap::new();
        loop {
            let delivery = tokio::select! {
                delivery = attachment.deliveries.recv() => match delivery {
                    Some(delivery) => delivery,
                    None => break,
                },
                gone = attachment.gone.recv() => {
                    if let Some(task) = gone.and_then(|peer| watches.remove(&peer)) {
                        task.abort();
                    }
                    continue;
                }
                () = nexus_link::stopped(&stop) => break,
            };
            let (peer, device) = (delivery.peer, delivery.device);
            match delivery.message {
                Message::Command(command) if command.thread_id == thread => {
                    let (wb, backend, performer, replier) =
                        (self.clone(), backend.clone(), performer.clone(), replier.clone());
                    tokio::spawn(async move {
                        let id = command.id.clone();
                        let state = move |state: &str, reason: Option<&str>| {
                            replier.send(
                                peer,
                                Message::CommandState(CommandState {
                                    id: id.clone(),
                                    state: state.into(),
                                    reason: reason.map(String::from),
                                }),
                            );
                        };
                        wb.control_direct(
                            backend.as_ref(),
                            &device,
                            &command.id,
                            &command.thread_id,
                            command.action,
                            performer.as_ref(),
                            &state,
                        )
                        .await;
                    });
                }
                Message::Watch(watch) if watch.thread_id == thread => {
                    if let Some(old) = watches.remove(&peer) {
                        old.abort();
                    }
                    let replier = replier.clone();
                    let send: super::watch::Send = Arc::new(move |message| replier.send(peer, message));
                    let task = tokio::spawn(super::watch::watch(
                        self.clone(),
                        backend.clone(),
                        device,
                        local.to_string(),
                        thread.to_string(),
                        watch.after,
                        performer.clone(),
                        send,
                    ));
                    watches.insert(peer, task.abort_handle());
                }
                Message::Unwatch { thread_id } if thread_id == thread => {
                    if let Some(task) = watches.remove(&peer) {
                        task.abort();
                    }
                }
                _ => {}
            }
        }
        for task in watches.values() {
            task.abort();
        }
    }
}
