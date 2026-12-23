//! What a cloud machine says of its sessions on its control connection: the settings in force, the usage limit that
//! stopped a turn, what still runs and the next wake-up. Gateway keeps it, so every app sees it, also while the machine
//! sleeps. All of it goes after each connect, then what changed. An older Gateway skips the frame:
//!
//! `{ "type": "sessionFacts", "sessions": [<nexus_workbench::session_rows::SessionFacts>] }`
//!
//! - **Only a cloud machine.** A paired server dials out too, and its sessions are not Gateway's.
//! - **Secrets** the host knows are taken out first, as in the history upload. Without that, nothing goes.
//! - **The continue at a limit's reset** stays here ([`nexus_workbench::Workbench::continue_at_resets`]): the frame
//!   never says `leftToGateway`, so Gateway does not do it a second time.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use nexus_workbench::Workbench;
use nexus_workbench::session_feed::Moved;
use serde_json::{Value, json};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::mpsc;

use crate::secrets::{UNAVAILABLE, UploadSecrets};
use crate::server::Server;

/// The least time between two reads of what changed.
const EVERY: Duration = Duration::from_secs(1);
/// The most sessions of a frame. Gateway reads no more.
const SESSIONS: usize = 50;
/// A frame gets no further session past this. Gateway reads 256 KiB.
const BYTES: usize = 128 * 1024;

/// The frames for a control connection that just opened. They stop when the receiver goes.
pub(super) fn start(server: &Arc<Server>) -> mpsc::Receiver<String> {
    let (frames, said) = mpsc::channel(1);
    let secrets = server.tools_host.as_ref().and_then(|host| host.upload_secrets());
    if let Some(secrets) = secrets.filter(|_| server.on_cloud()) {
        // Before the first read, so no change falls between the two.
        let moves = server.hub.moves();
        let workbench = server.api.workbench().clone();
        nexus_task::spawn(async move {
            tokio::select! {
                () = frames.closed() => {}
                () = tell(workbench, secrets, moves, &frames) => {}
            }
        });
    }
    said
}

/// Sends every session's facts, then those that changed.
pub(crate) async fn tell(
    workbench: Workbench,
    secrets: UploadSecrets,
    mut moves: broadcast::Receiver<Moved>,
    frames: &mpsc::Sender<String>,
) {
    let mut told: HashMap<String, Value> = HashMap::new();
    // None: every session.
    let mut ids: Option<BTreeSet<String>> = None;
    loop {
        match read(&workbench, &secrets, ids.take()).await {
            Ok(now) => {
                let changed: Vec<Value> = now
                    .into_iter()
                    .filter(|(id, facts)| told.get(id) != Some(facts))
                    .map(|(id, facts)| {
                        told.insert(id, facts.clone());
                        facts
                    })
                    .collect();
                for frame in in_frames(changed) {
                    if frames.send(frame).await.is_err() {
                        return;
                    }
                }
                ids = Some(BTreeSet::new());
            }
            // `ids` stays None, so the next change reads every session.
            Err(error) => eprintln!("nexus-host: could not tell Gateway about the sessions: {error}"),
        }
        if !moved(&mut moves, &mut ids).await {
            return;
        }
    }
}

/// Waits for a change, then [`EVERY`] for those that come with it. False: the host stops.
async fn moved(moves: &mut broadcast::Receiver<Moved>, ids: &mut Option<BTreeSet<String>>) -> bool {
    let mut due: Option<tokio::time::Instant> = None;
    loop {
        let moved = tokio::select! {
            () = tokio::time::sleep_until(due.unwrap_or_else(tokio::time::Instant::now)), if due.is_some() => return true,
            moved = moves.recv() => moved,
        };
        match moved {
            Ok(Moved::Text(_)) => continue,
            Ok(Moved::Session(id)) => {
                if let Some(ids) = ids {
                    ids.insert(id);
                }
            }
            Ok(Moved::Every) | Err(RecvError::Lagged(_)) => *ids = None,
            Err(RecvError::Closed) => return false,
        }
        due.get_or_insert_with(|| tokio::time::Instant::now() + EVERY);
    }
}

/// The facts of `ids`, without the secrets that the host knows.
async fn read(
    workbench: &Workbench,
    secrets: &UploadSecrets,
    ids: Option<BTreeSet<String>>,
) -> Result<Vec<(String, Value)>, String> {
    let redactor = secrets.snapshot().await.map_err(|_| UNAVAILABLE)?;
    let workbench = workbench.clone();
    let read = nexus_task::spawn_blocking(move || {
        let ids: Option<Vec<String>> = ids.map(|ids| ids.into_iter().collect());
        let mut read = Vec::new();
        for facts in workbench.session_facts(ids.as_deref())? {
            let mut wire = serde_json::to_value(&facts).map_err(|error| error.to_string())?;
            redactor.json_content(&mut wire).map_err(|_| UNAVAILABLE)?;
            read.push((facts.thread_id, wire));
        }
        Ok(read)
    });
    read.await.map_err(|error| error.to_string())?
}

/// `sessions` in as few frames as Gateway reads whole.
fn in_frames(sessions: Vec<Value>) -> Vec<String> {
    let mut frames: Vec<Vec<Value>> = Vec::new();
    let mut bytes = 0;
    for session in sessions {
        let length = session.to_string().len();
        match frames.last_mut() {
            Some(frame) if frame.len() < SESSIONS && bytes + length <= BYTES => {
                frame.push(session);
                bytes += length;
            }
            _ => {
                frames.push(vec![session]);
                bytes = length;
            }
        }
    }
    let frame = |sessions: Vec<Value>| json!({ "type": "sessionFacts", "sessions": sessions }).to_string();
    frames.into_iter().map(frame).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_sessions_go_in_frames_that_gateway_reads_whole() {
        let sessions = |count: usize, title: usize| {
            (0..count)
                .map(|n| json!({ "threadId": format!("th_{n}"), "title": "a".repeat(title) }))
                .collect::<Vec<_>>()
        };
        assert!(in_frames(Vec::new()).is_empty());
        assert_eq!(in_frames(sessions(SESSIONS, 1)).len(), 1);
        assert_eq!(in_frames(sessions(SESSIONS + 1, 1)).len(), 2);
        let large = in_frames(sessions(8, 40 * 1024));
        assert_eq!(large.len(), 3);
        assert!(large.iter().all(|frame| frame.len() < 256 * 1024));
    }
}
