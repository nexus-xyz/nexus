//! One linked phone on the link host: its messages, routed to this computer's handlers or to the attached run that owns
//! the thread.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nexus_link::channel::Accepted;
use nexus_link::message::{Bye, CommandState, Hello, Message};
use nexus_link::session::{App, Outbox};
use tokio::task::AbortHandle;

use super::host::Host;

/// How often a link looks whether the host still keeps it.
const LOOK: Duration = Duration::from_secs(5);
/// Every this many looks (a minute), the phone is checked again against the directory and the switch, and its "last
/// seen" kept.
const RECHECK_LOOKS: u32 = 12;

impl Host {
    /// Serves one verified link. A link that resumes a kept session joins it, and that session's own task goes on
    /// serving it: its watches and pending commands survive the drop.
    pub(super) async fn serve_peer(self: Arc<Self>, accepted: Accepted) {
        let Some(state) = self.state() else {
            return accepted.link.close(Bye::SignedOut).await;
        };
        if !state.enabled {
            let reason = if state.switch {
                Bye::Policy
            } else {
                Bye::RemoteControlOff
            };
            return accepted.link.close(reason).await;
        }
        let hello = Hello {
            name: state.info.name.clone(),
            generation: state.info.generation,
            capabilities: self.computer.capabilities(),
            direct: self.urls.borrow().clone(),
            server_time: nexus_link::auth::rfc3339(state.backend.control_now()),
            ..Hello::default()
        };
        let Some(App {
            device,
            mut inbox,
            outbox,
            ..
        }) = self.sessions.attach(accepted, hello)
        else {
            return;
        };
        let peer = self.next_peer();
        self.peers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(peer, outbox.clone());
        state.backend.link_peers(true);
        self.show();
        let wb = self.computer.workbench().clone();
        let identity = state.backend.identity().clone();
        let seen = |wb: &crate::Workbench| {
            if let Err(error) = wb.store().link_phone_seen(&identity, &device, crate::now_ms()) {
                eprintln!("nexus-workbench: device link: a linked phone was not recorded: {error}");
            }
        };
        seen(&wb);
        let mut watches: HashMap<String, AbortHandle> = HashMap::new();
        let mut look = tokio::time::interval_at(tokio::time::Instant::now() + LOOK, LOOK);
        let mut looks: u32 = 0;
        loop {
            let message = tokio::select! {
                message = inbox.recv() => match message {
                    Some(message) => message,
                    None => break,
                },
                _ = look.tick() => {
                    // The host let this phone go: another account, or Remote control off.
                    if !self.peers.lock().unwrap_or_else(|p| p.into_inner()).contains_key(&peer) {
                        break;
                    }
                    looks = looks.wrapping_add(1);
                    if looks.is_multiple_of(RECHECK_LOOKS) {
                        seen(&wb);
                        if self.phone_key(&device).await.is_none() {
                            // Revoked, or no longer granted: the link ends.
                            outbox.close(Bye::Revoked);
                            break;
                        }
                    }
                    continue;
                }
            };
            self.route(peer, &device, &state, message, &outbox, &mut watches);
        }
        for watch in watches.values() {
            watch.abort();
        }
        seen(&wb);
        self.forget(peer);
    }

    fn forget(&self, peer: u64) {
        self.hub.gone(peer);
        let empty = {
            let mut peers = self.peers.lock().unwrap_or_else(|p| p.into_inner());
            peers.remove(&peer);
            peers.is_empty()
        };
        if empty && let Some(state) = self.state() {
            state.backend.link_peers(false);
        }
        self.show();
    }

    fn route(
        self: &Arc<Self>,
        peer: u64,
        device: &str,
        state: &super::host::State,
        message: Message,
        outbox: &Outbox,
        watches: &mut HashMap<String, AbortHandle>,
    ) {
        let wb = self.computer.workbench().clone();
        let identity = state.backend.identity().clone();
        let local = |thread: &str| {
            wb.store()
                .control_by_sync(&identity, thread)
                .ok()
                .flatten()
                .map(|target| target.local)
        };
        match message {
            Message::Request { id, request } => {
                let (host, outbox, device) = (self.clone(), outbox.clone(), device.to_string());
                tokio::spawn(async move {
                    let reply = host.computer.request(&device, request).await;
                    outbox.send(Message::Reply { id, reply }).await;
                });
            }
            Message::Command(command) => {
                let thread = command.thread_id.clone();
                if local(&thread).is_none() {
                    if !self
                        .hub
                        .forward(&thread, peer, device, Message::Command(command.clone()))
                    {
                        outbox.try_send(Message::CommandState(CommandState {
                            id: command.id,
                            state: "rejected".into(),
                            reason: Some("unknown_thread".into()),
                        }));
                    }
                    return;
                }
                let (backend, outbox, device) = (state.backend.clone(), outbox.clone(), device.to_string());
                let performer = self.computer.performer();
                tokio::spawn(async move {
                    let id = command.id.clone();
                    let send = move |state: &str, reason: Option<&str>| {
                        outbox.try_send(Message::CommandState(CommandState {
                            id: id.clone(),
                            state: state.into(),
                            reason: reason.map(String::from),
                        }));
                    };
                    wb.control_direct(backend.as_ref(), &device, command, performer.as_ref(), &send)
                        .await;
                });
            }
            Message::Watch(watch) => {
                let thread = watch.thread_id.clone();
                if let Some(old) = watches.remove(&thread) {
                    old.abort();
                }
                let Some(local) = local(&thread) else {
                    if !self.hub.forward(&thread, peer, device, Message::Watch(watch)) {
                        outbox.try_send(Message::error(
                            None,
                            "unknown_thread",
                            Some("This computer has no such session."),
                        ));
                    }
                    return;
                };
                let outbox = outbox.clone();
                let send: super::watch::Send = Arc::new(move |message| outbox.try_send(message));
                let task = tokio::spawn(super::watch::watch(
                    wb.clone(),
                    state.backend.clone(),
                    device.to_string(),
                    local,
                    thread.clone(),
                    watch.after,
                    self.computer.performer(),
                    send,
                ));
                watches.insert(thread, task.abort_handle());
            }
            Message::Unwatch { thread_id } => match watches.remove(&thread_id) {
                Some(task) => task.abort(),
                None => {
                    let _ = self.hub.forward(
                        &thread_id,
                        peer,
                        device,
                        Message::Unwatch {
                            thread_id: thread_id.clone(),
                        },
                    );
                }
            },
            _ => {}
        }
    }
}
