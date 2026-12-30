//! A local bot's runs, in the desktop app while it is open ([`crate::Config::local_bot_runs`]), behind `NEXUS_BOTS`.
//! A personal bot that runs `local` is one whose runs Gateway leaves for its owner's app: on each schedules tick the
//! app renews the runs it holds, finishes the ones whose session ended, and claims new ones.
//!
//! A run of an agent's trigger starts only as the person approved it: else nothing starts, and the trigger is turned
//! off (`approval::trigger`).
//!
//! A claimed run starts the way a Workbench schedule's run does: a new session of the bot's agent and model, in the
//! project, worktree, permission mode, effort and payment its trigger's `filter.workbench` names (a moved schedule's,
//! [`super::to_bots`]), with the prompt Gateway built. The app tells Gateway the turn began just before the session
//! starts, so a run is never started twice. When the session's first turn ends, the run is finished: done when the
//! turn completed, with the agent's `OUTCOME:` line (else its last message) as the outcome.
//!
//! The runs the app holds are saved in the store ([`HeldRun`]), so a restart picks them up again ([`next_step`]): a
//! run whose session ended is finished, one whose agent is gone with the app is finished as failed, and one that never
//! began is started now while its lease holds, else left to lapse back to the queue. While the app is closed nothing
//! claims or renews: queued runs wait, and a lapsed run is Gateway's to retry (its turn never began) or to expire.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::run_failure;
use super::to_bots::agent_id;
use crate::event::{Effort, LimitStop, PermissionMode, SessionAgent, ThreadSummary, TurnStatus, Via, WbEvent};
use crate::project_links::ProjectLink;
use crate::{NewThread, NewWorktree, Workbench};

/// The most runs one tick claims.
const CLAIMS_PER_TICK: usize = 4;
/// The longest outcome line Gateway keeps.
const MAX_OUTCOME: usize = 1000;
/// The longest reply Gateway keeps.
const MAX_REPLY: usize = 8000;
/// The marker the run's prompt asks the agent to end with.
const OUTCOME: &str = "OUTCOME:";

/// Claude Code's id as sessions name it, which a bot may carry instead of [`agent_id`]'s `claude-code`.
const CLAUDE_SESSIONS_ID: &str = "claude";

/// Why a run with no project in its trigger does not start, and what the person does about it. Gateway shows the line
/// as the run's outcome in the bot's chat.
pub const NO_PROJECT: &str = "This bot works in no project, so this run has no folder to work in on this computer. \
     Pick a project in the bot's Works in, then run it again.";
/// See [`NO_PROJECT`].
pub const PROJECT_NOT_HERE: &str = "None of this bot's projects has a folder on this computer. Open one of them in \
     Nexus, or link its folder to the project, then run the bot again.";
/// See [`NO_PROJECT`].
pub const PROJECT_UNCLEAR: &str = "This bot's projects have more than one folder on this computer, so this run cannot \
     tell which to work in. Keep one project in the bot's Works in, or link one folder to it, then run the bot again.";

/// `POST`: claim the oldest queued run of the caller's local bots. 204 when none waits.
pub const CLAIM: &str = "/v1/bots/local/claim";

fn run_path(run_id: &str, action: &str) -> String {
    format!("/v1/bots/local/runs/{run_id}/{action}")
}

/// A run this app holds, as the store keeps it: what the claim answered, and how far the run got.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldRun {
    pub run_id: String,
    pub token: String,
    /// When the lease ends unless renewed, epoch milliseconds.
    pub lease_until_ms: i64,
    pub claimed_at: i64,
    /// Gateway heard the turn begin: the run is never retried from here.
    pub began: bool,
    /// The session the run started.
    pub thread_id: Option<String>,
    /// The claim as Gateway answered it: the bot, the trigger and the prompt.
    pub claim: Value,
    /// The Gateway session its agent spends in (`sess_…`), once its session opened one ([`run_body`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

/// The body every call about `run` starts from: its token, and its Gateway session once there is one. Gateway counts
/// that session's spend against the bot's cap; an older Gateway ignores the field.
pub fn run_body(run: &HeldRun) -> Value {
    let mut body = json!({ "token": run.token });
    if let Some(session) = &run.session_id {
        body["sessionId"] = json!(session);
    }
    body
}

/// The run among `runs` that session `thread_id` serves: one that began and started that session. Its id and token
/// let the session's bot setup calls through on the owner's own sign-in ([`crate::orchestra::bot_setup`]).
pub fn run_of_session<'a>(runs: &'a [HeldRun], thread_id: &str) -> Option<&'a HeldRun> {
    runs.iter().find(|run| {
        run.began && run.thread_id.as_deref() == Some(thread_id) && !run.run_id.is_empty() && !run.token.is_empty()
    })
}

/// Gateway's refusal of a renew when the run's session spent past the bot's cap: it moved the run to wait for the
/// person's decision, so the app stops the agent ([`OVER_CAP`]).
const SPEND_CAP: &str = "spend_cap";

/// What the run's session says when Gateway stopped the run at the bot's spending cap.
pub const OVER_CAP: &str =
    "This bot reached its spending cap, so Nexus stopped this run. Its chat asks what to do next.";

/// Gateway's answer when it does not know the run's `sessionId` (stale, raced, or in a form it does not take).
const NO_SESSION: &str = "no_session";

/// The body to send again when Gateway refused `body` only for its `sessionId`: the same call without it. A session id
/// Gateway can't place is bookkeeping, not a lost lease, so the run goes on. None for any other answer.
pub fn without_unknown_session(error: &nexus_client::Error, body: &Value) -> Option<Value> {
    let unknown = matches!(error, nexus_client::Error::Core(core) if core.status == 404 && core.code.as_deref() == Some(NO_SESSION));
    let mut body = body.clone();
    let had = body.as_object_mut()?.remove("sessionId").is_some();
    (unknown && had).then_some(body)
}

/// POSTs `body` to the run's `action`, sent once more without `sessionId` when Gateway does not know that session
/// ([`without_unknown_session`]).
async fn post_run(
    gateway: &nexus_client::Client,
    run_id: &str,
    action: &str,
    body: Value,
) -> nexus_client::Result<Value> {
    let path = run_path(run_id, action);
    match gateway.post(&path, body.clone()).await {
        Err(error) => match without_unknown_session(&error, &body) {
            Some(body) => {
                eprintln!(
                    "nexus-workbench: local bot run {run_id}: {action}: Gateway does not know its session; sent without it"
                );
                gateway.post(&path, body).await
            }
            None => Err(error),
        },
        answer => answer,
    }
}

/// Whether `error` is Gateway's refusal of a renew at the bot's spending cap.
pub fn over_cap(error: &nexus_client::Error) -> bool {
    matches!(error, nexus_client::Error::Core(core) if core.status == 409 && core.code.as_deref() == Some(SPEND_CAP))
}

/// What a tick does with a run it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Keep holding it.
    Renew,
    /// Start its session now: it was claimed, and the app stopped before the turn began.
    Start,
    /// End it.
    Finish {
        done: bool,
        outcome: Option<String>,
        reply: Option<String>,
    },
    /// Stop holding it: its lease lapsed before its turn began, so Gateway queues it again.
    Release,
}

/// Why a run whose agent is gone failed.
pub const AGENT_GONE: &str = "the app stopped while the agent ran, so its session ended unfinished";
/// Why a run whose session never started failed.
pub const NEVER_STARTED: &str = "the app stopped as the run's session was starting";

/// The step for `run` at `now`: `turn` is its session's first turn's end ([`first_turn`]) and `live` whether its agent
/// still runs in this app.
pub fn next_step(run: &HeldRun, turn: Option<TurnEnded>, live: bool, now: i64) -> Step {
    match (&run.thread_id, turn) {
        (Some(_), Some(TurnEnded { done: true, last, .. })) => Step::Finish {
            done: true,
            outcome: last.as_deref().and_then(outcome_of),
            reply: last.map(|last| clip(&last, MAX_REPLY)),
        },
        // A failed turn says why in a fixed line, unless the agent wrote its own outcome line. Its last message is
        // often the error itself, so it is not posted as the bot's reply.
        (Some(_), Some(TurnEnded { last, failure, .. })) => Step::Finish {
            done: false,
            outcome: last
                .as_deref()
                .and_then(marked_outcome)
                .or_else(|| failure.map(str::to_string)),
            reply: None,
        },
        (Some(_), None) if live => Step::Renew,
        (Some(_), None) => Step::Finish {
            done: false,
            outcome: Some(AGENT_GONE.into()),
            reply: None,
        },
        (None, _) if run.began => Step::Finish {
            done: false,
            outcome: Some(NEVER_STARTED.into()),
            reply: None,
        },
        (None, _) if run.lease_until_ms > now => Step::Start,
        (None, _) => Step::Release,
    }
}

/// The session creation id of attempt `attempt` of run `run_id`: a UUID, as [`crate::creation_thread_id`] needs, the
/// same for the same run and attempt, so a run is never started twice.
pub fn run_request_id(run_id: &str, attempt: u64) -> String {
    uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_OID,
        format!("nexus-bot-run:{run_id}:{attempt}").as_bytes(),
    )
    .to_string()
}

/// The agent Gateway names `id` by, the inverse of [`agent_id`]. Claude Code has two names: the registry's
/// `claude-code`, and the sessions' `claude` that the New bot page and Gateway's Nexus bot write. Gateway takes both as
/// one agent (its `same_agent`), so both run here.
pub fn agent_of(id: &str) -> Option<SessionAgent> {
    if id == CLAUDE_SESSIONS_ID {
        return Some(SessionAgent::Claude);
    }
    SessionAgent::ALL.into_iter().find(|agent| agent_id(*agent) == Some(id))
}

/// What a claim sends Gateway: the agents this app runs, every id [`agent_of`] takes, so Gateway hands this app only
/// runs it can start. An older Gateway reads no body and hands any run; [`Workbench::start_local_run`] lets go of one
/// whose agent does not run here.
pub fn claim_body() -> Value {
    let mut agents: Vec<&str> = SessionAgent::ALL.into_iter().filter_map(agent_id).collect();
    agents.push(CLAUDE_SESSIONS_ID);
    json!({ "agents": agents })
}

fn claim_mode(agent: SessionAgent, mode: &Value) -> Result<PermissionMode, String> {
    if mode.is_null() {
        return crate::start_resolver::rules::unchosen_mode(agent);
    }
    serde_json::from_value(mode.clone()).map_err(|_| "the run's trigger names an unreadable permission mode".into())
}

/// The Gateway projects bot `claim["bot"]` works in (its Works in).
pub fn bot_projects(claim: &Value) -> Vec<String> {
    let projects = claim["bot"]["projects"].as_array().into_iter().flatten();
    projects
        .filter_map(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// The project on this computer a run works in when its trigger names none (a person's message, Run now): the one
/// folder linked to the bot's projects. `links` are the links to [`bot_projects`] whose folder is here. A folder the
/// person put in a project (a manual link) wins over one that only shares its repository. An error says why none is
/// picked and what to do ([`NO_PROJECT`]).
pub fn bot_project(claim: &Value, links: &[ProjectLink]) -> std::result::Result<String, String> {
    let projects = bot_projects(claim);
    if projects.is_empty() {
        return Err(NO_PROJECT.into());
    }
    let folders = |manual: bool| {
        let mut folders: Vec<&str> = links
            .iter()
            .filter(|link| link.manual == manual && projects.contains(&link.gateway_project_id))
            .map(|link| link.local_project_id.as_str())
            .collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    };
    let picked = folders(true);
    let folders = if picked.is_empty() { folders(false) } else { picked };
    match folders.as_slice() {
        [] => Err(PROJECT_NOT_HERE.into()),
        [one] => Ok(one.to_string()),
        _ => Err(PROJECT_UNCLEAR.into()),
    }
}

/// The session a claimed run starts, from the claim (`bot`, `trigger`, `prompt`); an error names what is missing. The
/// project is the trigger's, else the bot's here ([`bot_project`], from `links`).
pub fn new_thread(claim: &Value, orchestration: bool, links: &[ProjectLink]) -> std::result::Result<NewThread, String> {
    let bot = &claim["bot"];
    let agent_name = bot["agent"].as_str().unwrap_or_default();
    #[cfg(feature = "muse")]
    if agent_name == SessionAgent::Muse.as_str() {
        return Err(super::to_bots::MUSE_BOT_REFUSAL.into());
    }
    let workbench = &claim["trigger"]["filter"]["workbench"];
    let project_id = match workbench["projectId"].as_str().filter(|id| !id.is_empty()) {
        Some(id) => id.to_string(),
        None => bot_project(claim, links)?,
    };
    let agent = agent_of(agent_name).ok_or_else(|| format!("this app does not run the agent {agent_name:?}"))?;
    let permission_mode = claim_mode(agent, &workbench["permissionMode"])?;
    let effort: Option<Effort> = serde_json::from_value(workbench["effort"].clone()).unwrap_or(None);
    let via: Via = serde_json::from_value(workbench["via"].clone()).unwrap_or(match bot["pays"].as_str() {
        Some("plan") => Via::Subscription,
        _ => Via::Nexus,
    });
    Ok(NewThread {
        name: None,
        project_id,
        agent,
        model: bot["model"].as_str().map(str::to_string),
        permission_mode,
        effort,
        via,
        provider: None,
        text: claim["prompt"].as_str().unwrap_or_default().to_string(),
        images: vec![],
        // In a folder of repositories, the one a moved schedule names (`repo`), as its own runs take it.
        worktree: workbench["worktree"].as_bool().unwrap_or(false).then(|| NewWorktree {
            repo: workbench["repo"].as_str().map(str::to_string),
            ..NewWorktree::default()
        }),
        parent: None,
        orchestration,
        fast: false,
    })
}

/// How a run's session's first turn ended ([`first_turn`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnEnded {
    /// It completed.
    pub done: bool,
    /// The agent's last message before the end (its own, not a sub-agent's).
    pub last: Option<String>,
    /// Why a turn that did not complete ended, as a fixed line ([`run_failure::failure_line`]). None for a completed
    /// turn.
    pub failure: Option<&'static str>,
}

/// What the app knows of a run's session's plan limit, for [`first_turn`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlanLimit {
    /// The session runs on the person's plan: Nexus moves a turn the plan refused to another account with room, else
    /// records a stop.
    pub plan: bool,
    /// The stop the app recorded (`ThreadSummary::limited`).
    pub stop: Option<LimitStop>,
}

impl PlanLimit {
    /// What `summary` says of its session's plan limit.
    pub fn of(summary: &ThreadSummary) -> Self {
        PlanLimit {
            plan: summary.via == Via::Subscription && summary.provider.is_none(),
            stop: summary.limited,
        }
    }
}

/// The first turn's end in `events`, skipping each turn Nexus continues by itself ([`continues`]).
pub fn first_turn(events: &[WbEvent], limit: PlanLimit) -> Option<TurnEnded> {
    let mut last = None;
    for (at, event) in events.iter().enumerate() {
        match event {
            WbEvent::Text { text, parent: None, .. } if !text.trim().is_empty() => last = Some(text.clone()),
            WbEvent::TurnEnd { error: Some(error), .. } if continues(error, &events[at + 1..], limit) => {}
            WbEvent::TurnEnd { status, .. } => {
                let done = *status == TurnStatus::Completed;
                let failure = (!done).then(|| run_failure::failure_line(&events[..=at], limit.stop));
                return Some(TurnEnded { done, last, failure });
            }
            _ => {}
        }
    }
    None
}

/// A turn that ended with `error` and that Nexus continues by itself has not ended; `after` are the events since.
/// Nexus retries a passing provider fault ([`crate::provider_retry`]). On the plan, a turn refused at its limit with no
/// stop recorded moves to another account (`Workbench::continue_elsewhere`), unless the move failed; or the
/// stop is still being recorded, and the next tick reads it. Every wait ends: the retry or the move writes a later
/// turn's end, a cancelled retry ends the agent ([`AGENT_GONE`]), and a failed move says so.
pub(super) fn continues(error: &str, after: &[WbEvent], limit: PlanLimit) -> bool {
    let moved_failed = || {
        after
            .iter()
            .any(|event| matches!(event, WbEvent::Notice { text, .. } if text.starts_with(crate::COULD_NOT_MOVE)))
    };
    crate::provider_retry::retrying(error)
        || (limit.plan && limit.stop.is_none() && run_failure::plan_refused(error) && !moved_failed())
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The outcome line in the agent's last message: its own `OUTCOME:` line ([`marked_outcome`]), else its last
/// non-empty line.
pub fn outcome_of(text: &str) -> Option<String> {
    marked_outcome(text).or_else(|| {
        let line = text.lines().map(str::trim).rfind(|line| !line.is_empty())?;
        (line.strip_prefix(OUTCOME).is_none()).then(|| clip(line, MAX_OUTCOME))
    })
}

/// The agent's own outcome line in `text`: the last `OUTCOME:` line with words after the marker, without it.
fn marked_outcome(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .filter_map(|line| line.trim().strip_prefix(OUTCOME).map(str::trim))
        .find(|line| !line.is_empty())
        .map(|line| clip(line, MAX_OUTCOME))
}

impl Workbench {
    /// One tick of the local bots (module docs): the held runs first, then new claims.
    pub(crate) async fn run_local_bots(&self) {
        if !self.config().local_bot_runs || !self.bots_on().await {
            return;
        }
        let Some(gateway) = self.inner.host.bots_gateway() else {
            return;
        };
        self.tend_held_runs(&gateway).await;
        for _ in 0..CLAIMS_PER_TICK {
            match gateway.post(CLAIM, claim_body()).await {
                Ok(claim) if claim.is_object() && claim.get("token").is_some() => {
                    let run = HeldRun {
                        run_id: claim["run"]["id"].as_str().unwrap_or_default().to_string(),
                        token: claim["token"].as_str().unwrap_or_default().to_string(),
                        lease_until_ms: claim["leaseUntilMs"].as_i64().unwrap_or_default(),
                        claimed_at: self.config().schedule_clock.now(),
                        began: false,
                        thread_id: None,
                        claim,
                        session_id: None,
                    };
                    self.hold_bot_run(&run);
                    self.start_local_run(&gateway, run).await;
                }
                Ok(_) => break,
                Err(error) => {
                    eprintln!("nexus-workbench: local bots: claim: {error}");
                    break;
                }
            }
        }
    }

    /// The local bot run this app holds that session `thread_id` serves ([`run_of_session`]). None: not a local run's
    /// session, or the store can't say.
    pub(crate) fn local_bot_run(&self, thread_id: &str) -> Option<HeldRun> {
        let runs = self.store().held_bot_runs(&self.config().scope).ok()?;
        run_of_session(&runs, thread_id).cloned()
    }

    /// Saves `run` as held, so a restart finds it.
    fn hold_bot_run(&self, run: &HeldRun) {
        let scope = self.config().scope;
        if let Err(error) = self.store().save_held_bot_run(&scope, run) {
            eprintln!("nexus-workbench: local bot run {}: {error}", run.run_id);
        }
    }

    fn release_bot_run(&self, run_id: &str) {
        if let Err(error) = self.store().forget_held_bot_run(run_id) {
            eprintln!("nexus-workbench: local bot run {run_id}: {error}");
        }
    }

    /// The step each held run takes ([`next_step`]), done against Gateway.
    async fn tend_held_runs(&self, gateway: &nexus_client::Client) {
        let scope = self.config().scope;
        let runs = match self.store().held_bot_runs(&scope) {
            Ok(runs) => runs,
            Err(error) => {
                eprintln!("nexus-workbench: local bots: {error}");
                return;
            }
        };
        let now = self.config().schedule_clock.now();
        for mut run in runs {
            self.note_run_session(&mut run);
            let (turn, live) = match &run.thread_id {
                Some(thread_id) => {
                    let events: Vec<WbEvent> = self
                        .reader()
                        .events_after(thread_id, 0)
                        .map(|events| events.into_iter().map(|stored| stored.event).collect())
                        .unwrap_or_default();
                    let limit = self
                        .record(thread_id)
                        .map_or_else(|_| PlanLimit::default(), |record| PlanLimit::of(&record.summary));
                    (first_turn(&events, limit), self.live(thread_id).is_some())
                }
                None => (None, false),
            };
            match next_step(&run, turn, live, now) {
                Step::Finish { done, outcome, reply } => {
                    // The line is a fixed one, or the agent's own outcome line: never its raw error.
                    if !done {
                        let why = outcome.as_deref().unwrap_or_default();
                        eprintln!("nexus-workbench: local bot run {}: ended failed: {why}", run.run_id);
                    }
                    let mut body = run_body(&run);
                    body["done"] = json!(done);
                    if let Some(outcome) = outcome {
                        body["outcome"] = json!(outcome);
                    }
                    if let Some(reply) = reply {
                        body["reply"] = json!(reply);
                    }
                    if let Err(error) = post_run(gateway, &run.run_id, "finish", body).await {
                        eprintln!("nexus-workbench: local bot run {}: finish: {error}", run.run_id);
                    }
                    self.release_bot_run(&run.run_id);
                }
                step @ (Step::Renew | Step::Start) => {
                    match post_run(gateway, &run.run_id, "renew", run_body(&run)).await {
                        Ok(lease) => {
                            run.lease_until_ms = lease["leaseUntilMs"].as_i64().unwrap_or(run.lease_until_ms);
                            self.hold_bot_run(&run);
                            if step == Step::Start {
                                self.start_local_run(gateway, run).await;
                            }
                        }
                        // Past the bot's spending cap: Gateway holds the run for the person's decision, and the agent
                        // stops spending now.
                        Err(error) if over_cap(&error) => {
                            self.stop_over_cap(&run);
                            self.release_bot_run(&run.run_id);
                        }
                        // A lost lease (the run ended, or lapsed) is final: stop holding it.
                        Err(error) => {
                            eprintln!("nexus-workbench: local bot run {}: {error}", run.run_id);
                            self.release_bot_run(&run.run_id);
                        }
                    }
                }
                Step::Release => self.release_bot_run(&run.run_id),
            }
        }
    }

    /// The links to the claimed bot's projects on `gateway` whose folder is on this computer, for [`bot_project`]: the
    /// project is open here and its folder still exists.
    fn bot_project_links(&self, gateway: &nexus_client::Client, claim: &Value) -> Vec<ProjectLink> {
        let projects = bot_projects(claim);
        if projects.is_empty() {
            return Vec::new();
        }
        let links = self.store().project_links_to(&gateway.options().base_url, &projects);
        let links = links.unwrap_or_else(|error| {
            eprintln!("nexus-workbench: local bots: project links: {error}");
            Vec::new()
        });
        links
            .into_iter()
            .filter(|link| {
                let project = self.project(&link.local_project_id);
                project.is_ok_and(|project| std::path::Path::new(&project.path).is_dir())
            })
            .collect()
    }

    /// Saves the Gateway session `run`'s session opened, the first time a tick sees it: the first of its session's
    /// Gateway sessions, the one its first turn spends in.
    fn note_run_session(&self, run: &mut HeldRun) {
        let Some(thread_id) = run.thread_id.as_deref().filter(|_| run.session_id.is_none()) else {
            return;
        };
        let session = self
            .record(thread_id)
            .ok()
            .and_then(|record| record.summary.nexus_sessions.first().cloned());
        if session.is_some() {
            run.session_id = session;
            self.hold_bot_run(run);
        }
    }

    /// Stops the agent of a run Gateway held at the bot's spending cap, saying so in its session.
    fn stop_over_cap(&self, run: &HeldRun) {
        let Some(thread_id) = &run.thread_id else { return };
        if let Err(error) = self.append(thread_id, WbEvent::notice(OVER_CAP.to_string())) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
        if let Err(error) = self.stop(thread_id) {
            eprintln!("nexus-workbench: local bot run {}: stop: {error}", run.run_id);
        }
    }

    /// Fails a held run with `why`, and stops holding it.
    async fn fail_local_run(&self, gateway: &nexus_client::Client, run: &HeldRun, why: &str) {
        eprintln!("nexus-workbench: local bot run {}: {why}", run.run_id);
        let mut body = run_body(run);
        body["done"] = json!(false);
        body["outcome"] = json!(clip(why, MAX_OUTCOME));
        let _ = post_run(gateway, &run.run_id, "finish", body).await;
        self.release_bot_run(&run.run_id);
    }

    /// Starts a held run's session (module docs), saving how far it got at each step, so a restart picks it up.
    async fn start_local_run(&self, gateway: &nexus_client::Client, mut run: HeldRun) {
        // Another of the owner's apps may run this agent: let go without failing the run, so its lease lapses and
        // Gateway hands it on. No app of this version runs a Muse Code bot, so that run ends here, with its refusal.
        let agent = run.claim["bot"]["agent"].as_str().unwrap_or_default();
        #[cfg(feature = "muse")]
        let refused_everywhere = agent == SessionAgent::Muse.as_str();
        #[cfg(not(feature = "muse"))]
        let refused_everywhere = false;
        if !refused_everywhere && agent_of(agent).is_none() {
            eprintln!(
                "nexus-workbench: local bot run {}: this app does not run the agent {agent:?}; letting it go",
                run.run_id
            );
            self.release_bot_run(&run.run_id);
            return;
        }
        let links = self.bot_project_links(gateway, &run.claim);
        let new = match new_thread(&run.claim, self.config().subsessions, &links) {
            Ok(new) => new,
            Err(why) => return self.fail_local_run(gateway, &run, &why).await,
        };
        if let Err(why) = self.project(&new.project_id) {
            let why = format!("its project is not on this computer: {why}");
            return self.fail_local_run(gateway, &run, &why).await;
        }
        // An agent's trigger runs only as the person approved it (`approval::trigger`).
        let claimed = &run.claim;
        if claimed["trigger"]["filter"]["workbench"]["createdBy"].is_string()
            && let (Some(bot_id), Some(trigger_id)) = (claimed["bot"]["id"].as_str(), claimed["trigger"]["id"].as_str())
            && let Err(why) = super::approval::trigger::run_as_approved(self, gateway, bot_id, trigger_id).await
        {
            return self.fail_local_run(gateway, &run, &why).await;
        }
        if let Err(error) = post_run(gateway, &run.run_id, "begin", run_body(&run)).await {
            eprintln!("nexus-workbench: local bot run {}: begin: {error}", run.run_id);
            self.release_bot_run(&run.run_id);
            return;
        }
        run.began = true;
        self.hold_bot_run(&run);
        let attempt = run.claim["run"]["attempt"].as_u64().unwrap_or(1);
        let request_id = run_request_id(&run.run_id, attempt);
        let thread = match self.create_thread_once(new, &request_id).await {
            Ok(thread) => thread,
            Err(why) => {
                let why = format!("its session did not start: {why}");
                return self.fail_local_run(gateway, &run, &why).await;
            }
        };
        let name = run.claim["bot"]["name"].as_str().unwrap_or("a bot");
        let text = format!("Nexus started this session for the bot “{name}”, from a run on this computer.");
        if let Err(error) = self.append(&thread.id, WbEvent::notice(text)) {
            eprintln!("nexus-workbench: {}: {error}", thread.id);
        }
        run.thread_id = Some(thread.id);
        self.hold_bot_run(&run);
    }
}

#[cfg(test)]
#[path = "local_bots_tests.rs"]
mod tests;
