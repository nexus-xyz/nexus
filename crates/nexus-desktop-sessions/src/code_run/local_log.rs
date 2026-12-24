//! The whole log of a session on this computer, over the core protocol: for a shared or exported copy, the points to
//! fork from, a sub-session's card and the Agents tab. An open session is followed instead (`session_logs.rs`).
//!
//! None sends the read the older way: the engine is away or too old, it refused, or it left an event out.

use nexus_protocol::args::ListSessionEventsArgs;
use nexus_protocol::ops::ListSessionEvents;
use nexus_protocol::session::EventBody;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::Client;
use nexus_workbench::event::StoredEvent;
use serde::Deserialize as _;
use serde_json::Value;

use super::session_logs::{SessionLogs, millis};

/// The arguments of `wb_thread_events`.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Older {
    thread_id: String,
    #[serde(default)]
    after_seq: i64,
}

impl SessionLogs {
    /// The answer of `wb_thread_events`, when `name` is that call.
    pub(super) async fn read_call(&self, name: &str, args: &Value) -> Option<Value> {
        if name != "wb_thread_events" {
            return None;
        }
        let args = Older::deserialize(args).ok()?;
        let events = self.log_after(&args.thread_id, args.after_seq).await?;
        serde_json::to_value(events).ok()
    }

    /// Every event of session `id` after event `after`.
    pub(super) async fn log_after(&self, id: &str, after: i64) -> Option<Vec<StoredEvent>> {
        read_log(&self.client()?, id, u64::try_from(after).ok()?).await
    }
}

async fn read_log(client: &Client, id: &str, mut after: u64) -> Option<Vec<StoredEvent>> {
    let mut log = Vec::new();
    // Events that come while this reads are for the next read, so a busy session cannot keep it going.
    let mut end = None;
    loop {
        let args = ListSessionEventsArgs {
            session: id.into(),
            after: Seq(after),
            ..ListSessionEventsArgs::default()
        };
        let page = client.call::<ListSessionEvents>(&args).await.ok()?;
        let end = *end.get_or_insert(page.head.0);
        let Some(last) = page.events.last().map(|event| event.seq.0) else {
            return Some(log);
        };
        for stored in page.events {
            let EventBody::Known(event) = stored.event else {
                return None;
            };
            log.push(StoredEvent {
                thread_id: id.into(),
                seq: i64::try_from(stored.seq.0).ok()?,
                at: millis(&stored.at),
                event: *event,
            });
        }
        if last >= end {
            return Some(log);
        }
        if last <= after {
            // An engine that gives the same page again would never end this.
            return None;
        }
        after = last;
    }
}

#[cfg(test)]
#[path = "local_log_tests.rs"]
mod tests;
