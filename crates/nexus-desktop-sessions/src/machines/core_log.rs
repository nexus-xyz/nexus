//! What comes next in a cloud session, over the core protocol.
//!
//! A session opens from Gateway's history (`history.rs`). A Gateway with the protocol then tells each new event and
//! the text as it streams, with the machine's own event numbers, so the transcript goes on while this app has no relay
//! to the machine. The relay's copy of an event is the same event ([`Followed::events`]). Of the streaming text only
//! one copy counts: the protocol's, while it is live.
//!
//! Without the protocol, or when the server ends the subscription, the relay goes on alone, as before.

use std::sync::{Arc, Weak};

use futures::StreamExt as _;
use nexus_protocol::session::{Delta as CoreDelta, EventBody, QueuedMessage, SessionPush, StoredEvent as CoreEvent};
use nexus_protocol::wire::{Seq, Time};
use nexus_protocol_client::{Client, Watch, WatchItem};
use nexus_task::SpawnBoxed as _;
use nexus_workbench::event::{Delta, NoticeKind, StoredEvent, UNREADABLE, WbEvent};

use super::core_queue::release;
use super::history::{HistoryRead, OMITTED};
use super::{Followed, Machines};
use crate::stream::{self, DraftSource, DraftStore};

/// The connection to Gateway, up or not. None: nobody is signed in, or this Gateway has no protocol.
pub type CoreSource = Arc<dyn Fn() -> Option<Client> + Send + Sync>;

/// How many sessions are followed at once: the last ones read. The server bounds a connection's subscriptions.
const AT_ONCE: usize = 8;

/// The subscription of one session's log. It ends when dropped.
pub(super) struct CoreLog {
    task: tokio::task::AbortHandle,
    /// The server said that what follows is live, so the streaming text comes from here.
    live: bool,
}

impl Drop for CoreLog {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Whether a session's log can come over the protocol.
#[derive(Default)]
pub(super) enum Log {
    #[default]
    Unasked,
    Watched(CoreLog),
    /// The server ended it: the relay goes on.
    Refused,
}

impl Followed {
    /// The protocol tells this session's streaming text, so the relay's copy of it is not needed.
    pub(super) fn streams_over_core(&self) -> bool {
        matches!(&self.log, Log::Watched(log) if log.live)
    }
}

/// An event as the workbench has it. One this version cannot read, or the server did not keep, holds its place with a
/// notice, as in a page of the history.
fn event_of(thread: &str, stored: CoreEvent) -> Option<StoredEvent> {
    let event = match stored.event {
        EventBody::Known(event) => *event,
        EventBody::Omitted { .. } => NoticeKind::Omitted.notice(OMITTED),
        EventBody::Unknown(_) => WbEvent::notice(UNREADABLE),
    };
    Some(StoredEvent {
        thread_id: thread.into(),
        seq: i64::try_from(stored.seq.0).ok()?,
        at: millis(&stored.at),
        event,
    })
}

fn millis(time: &Time) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&time.0).map_or(0, |time| time.timestamp_millis())
}

fn delta_of(thread: &str, delta: CoreDelta) -> Delta {
    Delta {
        thread_id: thread.into(),
        id: delta.id,
        text: delta.text,
        parent: delta.parent,
        offset: delta.offset.map(u64::from),
    }
}

impl Machines {
    /// Where cloud sessions' new events come from, from the next session that opens on.
    pub fn set_core(&self, core: CoreSource) {
        if let Ok(mut slot) = self.core.lock() {
            *slot = Some(core);
        }
        self.watch_rows();
    }

    /// Follows session `thread` on cloud machine `machine`, which shows events from Gateway's history. A window reads
    /// the session often, so this does nothing for one that is followed.
    pub(super) fn follow_log(&self, machine: &str, thread: &str) {
        let asked = self.with_server(machine, |server| {
            let cloud = server.setting.cloud.as_ref()?;
            // The machine's other sessions have no name on Gateway.
            let session = cloud
                .session_id
                .clone()
                .filter(|_| cloud.thread_id.as_deref() == Some(thread))?;
            let followed = server.followed.get(thread)?;
            let ready = followed.loaded && matches!(followed.history, Some(HistoryRead::Kept | HistoryRead::Empty));
            (ready && matches!(followed.log, Log::Unasked)).then_some(session)
        });
        let Some(session) = asked.flatten() else { return };
        let core = self.core.lock().ok().and_then(|core| core.clone());
        let Some(client) = core.and_then(|core| core()) else {
            return;
        };
        let (machines, name) = (self.me.clone(), thread.to_string());
        self.with_server(machine, |server| {
            let Some(followed) = server
                .followed
                .get_mut(thread)
                .filter(|one| matches!(one.log, Log::Unasked))
            else {
                return;
            };
            // Not the last event held: the machine can be ahead of Gateway, and a second copy changes nothing.
            let after = Seq(u64::try_from(followed.gateway_last).unwrap_or(0));
            let watch = client.watch_session(session, after);
            let task = self
                .runtime
                .spawn_boxed(read(machines, server.setting.id.clone(), name, watch));
            followed.log = Log::Watched(CoreLog {
                task: task.abort_handle(),
                live: false,
            });
        });
        self.keep_latest((machine.to_string(), thread.to_string()));
    }

    /// Ends the subscriptions of the sessions that were opened longest ago. One that opens again goes on from its last
    /// event.
    fn keep_latest(&self, opened: (String, String)) {
        let Ok(mut open) = self.core_open.lock() else { return };
        open.retain(|one| *one != opened);
        open.push_back(opened);
        let over = open.len().saturating_sub(AT_ONCE);
        let ended: Vec<_> = open.drain(..over).collect();
        drop(open);
        for (machine, thread) in ended {
            self.with_server(&machine, |server| {
                if let Some(followed) = server.followed.get_mut(&thread) {
                    followed.log = Log::Unasked;
                    followed.queue.forget();
                }
            });
            clear_drafts(&machine, &thread);
        }
    }

    /// Takes one thing the server told of session `thread`. False: it was the last one.
    fn told_over_core(&self, machine: &str, thread: &str, item: WatchItem<SessionPush>) -> bool {
        let source = DraftSource::Core(machine.into());
        let queue = |queue: Option<Vec<QueuedMessage>>| {
            let there = self.over_core(machine, thread);
            let own = there.as_ref().map(|(_, session)| self.own_holds.of(session));
            let own = own.unwrap_or_default();
            let take = |server: &mut super::Server| {
                let followed = server.followed.get_mut(thread)?;
                Some(followed.queue.take(queue, &own))
            };
            let left = self.with_server(machine, take).flatten().unwrap_or_default();
            if let Some((client, session)) = there {
                self.own_holds.remove(&session, &left.over);
                if !left.release.is_empty() {
                    let own = self.own_holds.clone();
                    self.runtime.spawn_boxed(release(client, session, left.release, own));
                }
            }
        };
        let live = |live: bool| {
            self.with_server(machine, |server| {
                if let Some(Log::Watched(log)) = server.followed.get_mut(thread).map(|followed| &mut followed.log) {
                    log.live = live;
                }
            });
        };
        match item {
            WatchItem::Push(SessionPush::Events(page)) => {
                let events: Vec<_> = page
                    .events
                    .into_iter()
                    .filter_map(|one| event_of(thread, one))
                    .collect();
                for stored in &events {
                    self.result_revisions.event(machine, stored);
                    stream::event_from(&source, thread, &stored.event);
                }
                self.with_server(machine, |server| {
                    if let Some(followed) = server.followed.get_mut(thread) {
                        for stored in events {
                            followed.gateway_last = followed.gateway_last.max(stored.seq);
                            followed.events.insert(stored.seq, (stored.at, stored.event));
                        }
                    }
                });
                self.changed(machine);
            }
            WatchItem::Push(SessionPush::Live(now)) => {
                // It says the whole of what streams, so what either producer had before goes.
                clear_drafts(machine, thread);
                live(true);
                for partial in now.partials {
                    stream::delta_from(&source, &delta_of(thread, partial));
                }
                queue(now.queue);
                self.changed(machine);
            }
            WatchItem::Push(SessionPush::Delta(push)) => {
                if stream::delta_from(&source, &delta_of(thread, push.delta)) {
                    self.tell(machine, true);
                }
            }
            WatchItem::Push(SessionPush::Queue(push)) => {
                queue(Some(push.queue));
                self.changed(machine);
            }
            // The windows know what an agent asks for from the session's summary.
            WatchItem::Push(SessionPush::Requests(_)) => {}
            // The client watches again by itself. Until `sessionLive` comes, the relay tells the text.
            WatchItem::Push(SessionPush::Lagged(_)) | WatchItem::Started { .. } => live(false),
            // `Restarted`: the server's log is shorter than it was. The machine has the whole of it.
            WatchItem::Push(SessionPush::Ended(_)) | WatchItem::Restarted(_) | WatchItem::Ended(_) => return false,
        }
        true
    }
}

/// Reads `watch` until the server ends it, or the connection closes for good. The machines do not live on for it.
async fn read(machines: Weak<Machines>, machine: String, thread: String, mut watch: Watch<SessionPush>) {
    let mut refused = false;
    while let Some(item) = watch.next().await {
        let Some(machines) = machines.upgrade() else { return };
        if !machines.told_over_core(&machine, &thread, item) {
            refused = true;
            break;
        }
    }
    // The connection closed for good, such as after a sign-out: the next one is asked when the session is read.
    let Some(machines) = machines.upgrade() else { return };
    machines.with_server(&machine, |server| {
        if let Some(followed) = server.followed.get_mut(&thread) {
            followed.log = if refused { Log::Refused } else { Log::Unasked };
            followed.queue.forget();
        }
    });
    clear_drafts(&machine, &thread);
    machines.tell(&machine, true);
}

fn clear_drafts(machine: &str, thread: &str) {
    let store = DraftStore::Machine(machine.into());
    if let Ok(mut streams) = stream::streams().lock()
        && let Some(revision) = streams.thread_prefix_revision(&store, thread)
    {
        streams.discard_thread(&store, thread, revision);
    }
}

#[cfg(test)]
#[path = "core_log_tests.rs"]
pub(super) mod tests;
