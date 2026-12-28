use crate::acp_profile::ProfileId;
use crate::event::{SessionAgent, ThreadStatus, ThreadSummary, Via};
use crate::harness::harness;
use crate::store::custom::{CustomThread, CustomThreadStatus};

/// A session on an agent of the person's own, as every list has its sessions. One whose agent or state this version
/// cannot read has the state [`ThreadStatus::Error`].
pub fn summary(thread: CustomThread) -> ThreadSummary {
    let agent = SessionAgent::Acp;
    let readable = ProfileId::parse(&thread.profile).is_some();
    ThreadSummary {
        id: thread.id,
        project_id: thread.project_id,
        title: thread.title,
        name: thread.name,
        agent,
        model: None,
        permission_mode: harness(agent).default_mode(),
        effort: None,
        fast: false,
        via: Via::Nexus,
        provider: None,
        account: None,
        status: match thread.status {
            CustomThreadStatus::Known(status) if readable => status,
            _ => ThreadStatus::Error,
        },
        cost_usd: 0.0,
        nexus_sessions: Vec::new(),
        context_tokens: None,
        context_window: None,
        created_at: thread.created_at,
        updated_at: thread.updated_at,
        listed_at: None,
        acted_at: thread.acted_at,
        archived: thread.archived,
        pinned: thread.pinned,
        worktree: None,
        pull_requests: Vec::new(),
        created_pull_requests: Vec::new(),
        pending: None,
        capabilities: None,
        started_mode: None,
        parent_thread_id: None,
        source_thread_id: None,
        side_chat: false,
        spawned_by: None,
        handoff_from: None,
        group_id: None,
        depth: 0,
        cross_project: false,
        orchestration: false,
        waits_on: Vec::new(),
        pending_results: 0,
        start_choices: Vec::new(),
        action_requests: Vec::new(),
        halt: None,
        crew_paused: false,
        crew_tripped: false,
        crew_spend_trip: None,
        in_background: false,
        background: Vec::new(),
        background_total: 0,
        wake: None,
        at_depth_limit: false,
        opencode_mcp_reads: None,
        limited: None,
        aside: Default::default(),
    }
}
