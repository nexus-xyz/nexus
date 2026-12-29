//! The sessions of this computer as its engine tells them, in the words of the store's summaries, so the sidebar
//! builds the same list from either (`code.rs`).
//!
//! The fields that only a running agent has come from the older pushes, as for a summary of the store
//! (`services/live_fields.rs`).

use nexus_protocol::details::{SessionDetails, SessionStatus, SideChat};
use nexus_protocol::rows::{Limited, Listing, SessionRow};
use nexus_protocol::wire::Time;
use nexus_workbench::branch_changes::BranchChanges;
use nexus_workbench::event::{
    Effort, HandoffFrom, LimitStop, PermissionMode, Review, SessionAgent, ThreadStatus, ThreadSummary, Via, Worktree,
};
use nexus_workbench::provider::InstanceId;
use nexus_workbench::snooze::Aside;

use super::SessionScope;

/// The sessions of `rows` and the chats beside them, for a window that shows `scope`, and the account-free sessions with
/// `include_local`. None: the store has to say all of them. A row is of another organization, because the engine has
/// not heard of a switch yet, or it says something that this app does not know, such as an agent of a newer engine.
pub(super) fn summaries(
    rows: &mut dyn Iterator<Item = &SessionRow>,
    scope: &SessionScope,
    include_local: bool,
) -> Option<Vec<ThreadSummary>> {
    let org = scope.as_str().split_once('|').map(|(_, org)| org);
    let org = org.filter(|org| !org.is_empty());
    // A row with no organization can be the account's or account-free, and only the store tells them apart.
    if org.is_none() && !scope.is_local() && !include_local {
        return None;
    }
    let mut all = Vec::new();
    for row in rows {
        let ours = row.org.as_deref() == org || (include_local && row.org.is_none());
        if !ours {
            return None;
        }
        let details = row.details.as_deref()?;
        let session = summary(row, details)?;
        all.extend(details.side_chats.iter().map(|side| beside(&session, side)));
        all.push(session);
    }
    Some(all)
}

fn ms(time: &Time) -> i64 {
    chrono::DateTime::parse_from_rfc3339(&time.0).map_or(0, |time| time.timestamp_millis())
}

fn status(status: &SessionStatus) -> ThreadStatus {
    match status {
        SessionStatus::Starting => ThreadStatus::Starting,
        SessionStatus::Running => ThreadStatus::Running,
        SessionStatus::Waiting => ThreadStatus::Approval,
        SessionStatus::Interrupted => ThreadStatus::Interrupted,
        SessionStatus::Failed => ThreadStatus::Error,
        _ => ThreadStatus::Idle,
    }
}

fn limited(limited: &Limited) -> LimitStop {
    LimitStop {
        resets_at: limited.resets_at.as_ref().map(ms),
        scheduled: limited.scheduled,
        credits: limited.credits,
    }
}

fn aside(listing: &Listing, updated_at: i64) -> Aside {
    Aside {
        snoozed_until: listing.snoozed_until.as_ref().map(ms),
        // The list asks only whether it is settled.
        settled_at: listing.settled.then_some(updated_at),
        ..Aside::default()
    }
}

/// Who pays, and the saved provider.
fn payer(provider: &str) -> (Via, Option<InstanceId>) {
    if provider == InstanceId::nexus().as_str() {
        (Via::Nexus, None)
    } else if provider.starts_with("subscription:") {
        (Via::Subscription, None)
    } else {
        (Via::Nexus, Some(InstanceId::new(provider.to_owned())))
    }
}

fn worktree(details: &SessionDetails) -> Option<Worktree> {
    let own = details.worktree.as_ref()?;
    Some(Worktree {
        // The protocol says no path, and the list shows none.
        path: String::new(),
        branch: own.branch.clone(),
        base: own.base.clone(),
        removed: own.removed,
        borrowed: own.borrowed,
        was: None,
        pull_request: details.pull_request.clone(),
        pull_requests: details.pull_requests.clone(),
        created_pull_requests: Vec::new(),
        review: details.review.as_ref().map(|review| Review {
            number: review.number,
            url: review.url.clone(),
        }),
        changes: own.changes.map(|changes| BranchChanges {
            files: Vec::new(),
            file_count: changes.files,
            added: changes.added,
            removed: changes.removed,
            uncommitted: false,
            seq: 0,
        }),
    })
}

fn summary(row: &SessionRow, details: &SessionDetails) -> Option<ThreadSummary> {
    let listing = row.listing.as_ref()?;
    let updated_at = ms(&row.updated_at);
    let (via, provider) = payer(&details.provider);
    let worktree = worktree(details);
    Some(ThreadSummary {
        id: row.id.clone(),
        project_id: row.project.clone().unwrap_or_default(),
        title: row.title.clone(),
        name: row.name.clone().filter(|name| !name.is_empty()),
        agent: SessionAgent::parse(row.agent.as_deref()?)?,
        model: row.model.clone(),
        permission_mode: PermissionMode::parse(row.mode.as_deref()?)?,
        effort: match row.effort.as_deref() {
            Some(effort) => Some(Effort::parse(effort)?),
            None => None,
        },
        fast: row.fast.unwrap_or_default(),
        via,
        provider,
        account: details.account.clone(),
        status: status(&details.status),
        cost_usd: details.cost_usd,
        nexus_sessions: Vec::new(),
        context_tokens: details.context_tokens,
        context_window: details.context_window,
        created_at: ms(&row.created_at),
        updated_at,
        listed_at: row.attention_at.as_ref().map(ms),
        acted_at: row.acted_at.as_ref().map(ms),
        archived: row.archived,
        pinned: listing.pinned,
        pull_requests: match worktree {
            Some(_) => Vec::new(),
            None => details.pull_requests.clone(),
        },
        worktree,
        created_pull_requests: Vec::new(),
        pending: None,
        capabilities: None,
        started_mode: None,
        parent_thread_id: row.parent.clone(),
        source_thread_id: details.source.clone(),
        side_chat: false,
        spawned_by: details.started_by.clone(),
        handoff_from: match &row.handoff_from {
            Some(from) => Some(HandoffFrom {
                thread_id: from.session.clone(),
                title: from.title.clone(),
                agent: SessionAgent::parse(&from.agent)?,
            }),
            None => None,
        },
        group_id: details.group.clone(),
        depth: 0,
        cross_project: details.cross_project,
        orchestration: details.orchestration,
        waits_on: Vec::new(),
        pending_results: 0,
        start_choices: Vec::new(),
        action_requests: Vec::new(),
        halt: details.halted.clone(),
        crew_paused: false,
        crew_tripped: false,
        crew_spend_trip: None,
        in_background: false,
        background: Vec::new(),
        background_total: 0,
        wake: None,
        at_depth_limit: details.at_depth_limit,
        opencode_mcp_reads: None,
        limited: row.limited.as_ref().map(limited),
        aside: aside(listing, updated_at),
    })
}

/// A side chat of `session`: the list reads only what it does.
fn beside(session: &ThreadSummary, side: &SideChat) -> ThreadSummary {
    ThreadSummary {
        id: side.id.clone(),
        side_chat: true,
        archived: false,
        source_thread_id: Some(session.id.clone()),
        parent_thread_id: None,
        status: status(&side.status),
        updated_at: ms(&side.updated_at),
        listed_at: side.attention_at.as_ref().map(ms),
        limited: side.limited.as_ref().map(limited),
        ..session.clone()
    }
}
