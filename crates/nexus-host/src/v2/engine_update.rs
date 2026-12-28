//! The `engineUpdate` operation: what an update of this service waits for, from the lease that `host_reserve` reads
//! ([`nexus_workbench::lease`]).
//!
//! Only the app's own service has it, and only for a client on this computer: that app replaces the service. Gateway
//! relays no call to it. An agent has no part in it: what it holds opens no connection.

use std::collections::HashSet;
use std::time::Duration;

use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::engine_update::{EngineUpdateChanged, UpdateHold, UpdateHoldKind};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use nexus_protocol::wire::Time;
use nexus_workbench::Workbench;
use nexus_workbench::lease::{Claim, Lease, Reserve, Work};
use nexus_workbench::session_feed::Moved;
use tokio::sync::broadcast::{self, error::RecvError};

use super::calls::{Answer, Client, args, failed, ok, read};
use super::watch::{Over, Pushes};
use crate::server::{Peer, Server};

/// A program that ends in a terminal moves no session, so the lease is read again this often.
pub(super) const EVERY: Duration = Duration::from_secs(2);
/// Changes go at most this often.
const PACE: Duration = Duration::from_millis(250);

/// Whether `server` tells a client at `peer` what an update waits for.
pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    server.local.is_some() && peer == Peer::Local
}

fn kind(work: Work) -> UpdateHoldKind {
    match work {
        Work::Approval | Work::Review => UpdateHoldKind::Question,
        Work::Command | Work::Watch => UpdateHoldKind::Command,
        Work::Shell => UpdateHoldKind::Terminal,
        Work::Subagent => UpdateHoldKind::Subagent,
        Work::Wakeup => UpdateHoldKind::WakeUp,
        Work::Mcp => UpdateHoldKind::Tool,
        Work::Setup => UpdateHoldKind::Setup,
        Work::Install => UpdateHoldKind::AgentInstall,
        // The others hold no update.
        Work::Turn
        | Work::Linked
        | Work::Starting
        | Work::KeepAwake
        | Work::Schedule
        | Work::Browser
        | Work::Preview
        | Work::SessionHold => UpdateHoldKind::Turn,
    }
}

fn time(at: i64) -> Option<Time> {
    let at = chrono::DateTime::from_timestamp_millis(at)?;
    Some(Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)))
}

/// What holds an update in `lease`. `sees`: whether the app sees that session.
fn holds(lease: &Lease, mut sees: impl FnMut(&Claim, &str) -> Answer<bool>) -> Answer<Vec<UpdateHold>> {
    let claims: Vec<&Claim> = lease.holding(Reserve::Update).collect();
    let commands: HashSet<&str> = claims
        .iter()
        .filter(|claim| claim.work == Work::Command)
        .map(|claim| claim.thread.as_str())
        .collect();
    let mut found = Vec::new();
    for claim in &claims {
        // A watched command has a claim of its own already.
        if claim.work == Work::Watch && commands.contains(claim.thread.as_str()) {
            continue;
        }
        let session = claim.own.as_deref().unwrap_or(&claim.thread);
        let seen = !session.is_empty() && sees(claim, session)?;
        // The name of an agent belongs to this computer, and to no session.
        let titled = seen || claim.work == Work::Install;
        let hold = UpdateHold {
            kind: kind(claim.work),
            session: seen.then(|| session.to_owned()),
            title: Some(claim.title.clone()).filter(|title| titled && !title.is_empty()),
            task: claim.task.clone().filter(|_| seen),
            terminal: claim.terminal.clone().filter(|_| seen),
            since: claim.since.and_then(time),
        };
        if !found.contains(&hold) {
            found.push(hold);
        }
    }
    Ok(found)
}

async fn now(client: &Client) -> Answer<Vec<UpdateHold>> {
    let shows_own = client.custom_agents("").is_ok();
    read(client.workbench(), move |workbench: &Workbench| {
        holds(&workbench.lease(), |claim, session| match claim.own.is_some() {
            true => Ok(shows_own && workbench.custom_acp_history().thread(session).is_ok()),
            false => workbench.holds_session(session).map_err(failed),
        })
    })
    .await
}

pub(super) async fn watch(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    let opened = || {
        client.reachable()?;
        if !offered(&client.server, client.peer) {
            let message = "Only an app on this computer hears what an update of its service waits for.";
            return Err(ErrorObject::new("unknown_call", message));
        }
        args::<ops::WatchEngineUpdate>(given)
    };
    match opened() {
        Ok(Empty {}) => {}
        Err(error) => return pushes.answer(id, Err(error)).await,
    }
    let answer = ok::<ops::WatchEngineUpdate>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let mut sent: Option<Vec<UpdateHold>> = None;
    loop {
        let waits_for = match now(client).await {
            Ok(waits_for) => waits_for,
            Err(error) => return Err(pushes.end(error).await),
        };
        if sent.as_ref() != Some(&waits_for) {
            let all = EngineUpdateChanged {
                waits_for: waits_for.clone(),
            };
            pushes.send("engineUpdateChanged", &all).await?;
            sent = Some(waits_for);
        }
        tokio::time::sleep(PACE).await;
        tokio::select! {
            other = work_moved(&mut moves) => other?,
            () = tokio::time::sleep(EVERY) => {}
        }
    }
}

/// Waits until a session or what this computer shows changed. Streamed text changes no work.
async fn work_moved(moves: &mut broadcast::Receiver<Moved>) -> Result<(), Over> {
    loop {
        match moves.recv().await {
            Ok(Moved::Text(_) | Moved::Clone) => {}
            Ok(_) | Err(RecvError::Lagged(_)) => return Ok(()),
            Err(RecvError::Closed) => return Err(Over),
        }
    }
}
