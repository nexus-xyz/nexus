//! The `details` of a row (docs/protocol, "Session details"), for a list that asked for them.

use nexus_protocol::details::{ReviewedPull, SessionDetails, SessionStatus, SessionWorktree, SideChat, SpendLimit};
use nexus_protocol::rows::Limited;
use nexus_protocol::workspace::DiffTotal;

use super::{count, limited};
use crate::Workbench;
use crate::event::{ThreadStatus, ThreadSummary};
use crate::start_resolver::route_id;
use crate::turn_results::wire_time;

fn status(status: ThreadStatus) -> SessionStatus {
    match status {
        ThreadStatus::Idle => SessionStatus::Idle,
        ThreadStatus::Starting => SessionStatus::Starting,
        ThreadStatus::Running => SessionStatus::Running,
        ThreadStatus::Approval => SessionStatus::Waiting,
        ThreadStatus::Interrupted => SessionStatus::Interrupted,
        ThreadStatus::Error => SessionStatus::Failed,
    }
}

impl Workbench {
    /// The details of `summary`, a session as the store has it, with its `side_chats`.
    pub(super) fn details_of(&self, mut summary: ThreadSummary, side_chats: Vec<ThreadSummary>) -> SessionDetails {
        self.fill_live_fields(&mut summary);
        let taken_over = crate::nexus_takeover::taken_over(self, &summary);
        let plan_agent = taken_over.as_ref().map(|back| back.agent.as_str().to_owned());
        let plan_pays_from = taken_over
            .or_else(|| crate::plan_then_key::way_back(self, &summary))
            .map(|back| wire_time(back.resets_at));
        let plan_credits_until = crate::past_plan::picked(self, &summary).map(|back| wire_time(back.resets_at));
        let worktree = summary.worktree.as_ref();
        SessionDetails {
            machine_session: None,
            status: status(summary.status),
            provider: match &summary.provider {
                Some(saved) => saved.as_str().to_owned(),
                None => route_id(summary.via, summary.agent).as_str().to_owned(),
            },
            plan_pays_from,
            plan_agent,
            plan_credits_until,
            cost_usd: summary.cost_usd,
            context_tokens: summary.context_tokens,
            context_window: summary.context_window,
            pull_requests: summary.pulls().into_iter().map(str::to_owned).collect(),
            pull_request: summary.latest_pull().map(str::to_owned),
            review: worktree
                .and_then(|worktree| worktree.review.as_ref())
                .map(|review| ReviewedPull {
                    number: review.number,
                    url: review.url.clone(),
                }),
            worktree: worktree.map(|worktree| SessionWorktree {
                branch: worktree.branch.clone(),
                base: worktree.base.clone(),
                removed: !worktree.is_there(),
                borrowed: worktree.borrowed,
                changes: worktree.changes.as_ref().map(|changes| DiffTotal {
                    files: changes.file_count,
                    added: changes.added,
                    removed: changes.removed,
                }),
            }),
            loaded: self.capabilities(&summary.id).is_some(),
            started_mode: summary.started_mode.map(|mode| mode.as_str().to_owned()),
            open_requests: count(summary.start_choices.len() + summary.action_requests.len()),
            account: summary.account,
            started_by: summary.spawned_by,
            source: summary.source_thread_id,
            group: summary.group_id,
            cross_project: summary.cross_project,
            orchestration: summary.orchestration,
            at_depth_limit: summary.at_depth_limit,
            waits_on: summary.waits_on,
            unread_results: summary.pending_results,
            halted: summary.halt,
            paused: summary.crew_paused,
            spend_limit: summary.crew_spend_trip.map(|trip| SpendLimit {
                cap_usd: trip.cap_usd,
                spent_usd: trip.spent_usd,
            }),
            side_chats: side_chats.into_iter().map(|side| self.side_chat_of(side)).collect(),
        }
    }

    fn side_chat_of(&self, mut side: ThreadSummary) -> SideChat {
        self.fill_live_fields(&mut side);
        let limited: Option<Limited> = side.limited.map(limited);
        SideChat {
            machine_session: None,
            status: status(side.status),
            updated_at: wire_time(side.updated_at),
            attention_at: side.listed_at.map(wire_time),
            limited,
            id: side.id,
        }
    }
}
