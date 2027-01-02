//! A session with an agent that a test plays, for the core protocol's scenarios (feature `core-test-support`). It has
//! no agent process: the workbench's own code stores what the test makes the agent do.

use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};

use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

use crate::driver::{self, Out, Start};
use crate::event::{PermissionMode, SessionAgent, ThreadStatus, WbEvent};
use crate::session_owner::SessionOwner;
use crate::store::ThreadRecord;
use crate::{Asked, Input, Live, Result, Turn, TurnPhase, Workbench, now_ms, test_live};

/// The session's facts, as a test sets them.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub id: String,
    pub title: String,
    pub scope: String,
    pub parent: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// More of its summary, over the plain one a test starts from.
    pub summary: Map<String, Value>,
    /// Where its agent works. The session has no project all the same.
    pub folder: PathBuf,
}

/// One session, and its agent's side of it.
pub struct PlayedSession {
    workbench: Workbench,
    id: String,
    live: Arc<Live>,
    told: mpsc::UnboundedReceiver<String>,
}

/// See [`PlayedSession::holds_status`].
pub struct StatusHeld<'a>(#[expect(dead_code, reason = "dropping it lets the status go")] MutexGuard<'a, ()>);

fn record(facts: &Facts, status: &str) -> Result<ThreadRecord> {
    let mut summary = json!({
        "id": facts.id, "projectId": "", "title": facts.title, "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": status, "costUsd": 0.0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": facts.created_at, "updatedAt": facts.updated_at,
        "archived": false, "worktree": null, "parentThreadId": facts.parent,
    });
    for (field, value) in &facts.summary {
        summary[field] = value.clone();
    }
    Ok(ThreadRecord {
        summary: serde_json::from_value(summary).map_err(|error| error.to_string())?,
        native_id: "native".into(),
        native_started: true,
        scope: facts.scope.clone().into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    })
}

impl Workbench {
    /// What new sessions start with now.
    pub fn new_session_config(&self) -> crate::Config {
        self.config()
    }

    /// Gateway says whose the sign-in with `token` is.
    pub fn name_sign_in(&self, token: &str, person: &str) -> Result<()> {
        let identity = crate::session_choice::sign_in_identity(token);
        self.store().set_sign_in_person(&identity, Some(person))?;
        self.inner.host.moved(crate::session_feed::Moved::Every);
        Ok(())
    }

    /// A running session whose log holds `events`. The turn they leave open is the one under way.
    pub fn play_session(&self, facts: &Facts, events: &[WbEvent]) -> Result<PlayedSession> {
        let running = events.iter().rev().find_map(|event| match event {
            WbEvent::TurnStart { turn_id } => Some(Some(turn_id.clone())),
            WbEvent::TurnEnd { .. } => Some(None),
            _ => None,
        });
        let running = running.flatten();
        let status = if running.is_some() { "running" } else { "idle" };
        let mut logged = Vec::new();
        let (owner, agent);
        {
            let store = self.store();
            store.set_folder_of_no_project(&facts.folder)?;
            let mut record = record(facts, status)?;
            // Made now, by who is signed in.
            if self.in_org(&facts.scope) {
                record.scope = SessionOwner::new(&facts.scope, self.viewer().maker());
            }
            (owner, agent) = (record.scope.clone(), record.summary.agent);
            store.insert_thread(&record)?;
            for event in events {
                logged.push(store.append(&facts.id, facts.updated_at, event)?);
            }
        }
        let start = Start {
            on_subscription: false,
            mode: PermissionMode::Default,
            model: None,
            effort: None,
            fast: false,
            native_id: "native",
            resume: true,
            fork: false,
            cwd: "/",
            rewind: None,
            rewind_required: false,
            instructions: None,
            prompt: None,
            name: None,
            incognito: false,
        };
        // A test plays every agent with Claude's lines. What the agent can do is its own.
        let protocol = driver::protocol(SessionAgent::Claude, &start);
        let (live, mut input) = test_live::live_of(agent, protocol, owner);
        {
            let mut state = live.state();
            state.spawned = true;
            state.initialized = true;
            state.turns.extend(running.map(Turn::played));
        }
        for stored in &logged {
            asks(&live, &stored.event);
            live.marks().event(stored.seq, stored.at, &stored.event);
        }
        self.inner
            .live
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(facts.id.clone(), live.clone());
        // The agent reads its input, and ends when that closes.
        let (tells, told) = mpsc::unbounded_channel();
        let (workbench, id, played) = (self.clone(), facts.id.clone(), live.clone());
        nexus_task::spawn(async move {
            while let Some(Input::Line(line)) = input.recv().await {
                if let Some(request_id) = change(&line) {
                    let error = None;
                    let taken = workbench.handle(&id, &played, Out::Ack { request_id, error });
                    taken.expect("the agent takes a change");
                }
                let _ = tells.send(line);
            }
            let mut agents = workbench
                .inner
                .live
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            agents.remove(&id);
        });
        Ok(PlayedSession {
            workbench: self.clone(),
            id: facts.id.clone(),
            live,
            told,
        })
    }
}

/// The request of a line that changes the agent's model, effort, mode or speed.
fn change(line: &str) -> Option<String> {
    let line: Value = serde_json::from_str(line).ok()?;
    let changes = ["set_model", "set_permission_mode", "apply_flag_settings"];
    let kind = line["request"]["subtype"].as_str()?;
    changes
        .contains(&kind)
        .then(|| line["request_id"].as_str().map(str::to_owned))?
}

/// The agent waits for the answer to an `approval`.
fn asks(live: &Live, event: &WbEvent) {
    if let WbEvent::Approval {
        request_id,
        tool,
        input,
        tool_use_id,
        ..
    } = event
    {
        let asked = Asked {
            deny_only: false,
            tool: tool.clone(),
            input: input.clone(),
            owner: None,
            tool_use_id: tool_use_id.clone(),
            at: now_ms(),
            ui: None,
            nexus: None,
        };
        live.state().pending.insert(request_id.clone(), asked);
    }
}

impl PlayedSession {
    /// The lines the agent was told since the last call.
    pub fn told(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Ok(line) = self.told.try_recv() {
            lines.push(line);
        }
        lines
    }

    /// The agent does this: its event goes in the session's log, and the session's status follows.
    pub fn does(&self, event: WbEvent) -> Result<()> {
        asks(&self.live, &event);
        let moves = match &event {
            WbEvent::Approval { .. } => true,
            WbEvent::TurnStart { turn_id } => {
                let turns = &mut self.live.state().turns;
                if turns.iter().all(|turn| turn.id != *turn_id) {
                    turns.push_back(Turn::played(turn_id.clone()));
                }
                true
            }
            WbEvent::TurnEnd { turn_id, .. } => {
                self.live.state().turns.retain(|turn| turn.id != *turn_id);
                true
            }
            WbEvent::ModeChanged { mode, .. } => {
                let mode = *mode;
                self.workbench
                    .change(&self.id, |record| record.summary.permission_mode = mode)?;
                false
            }
            _ => false,
        };
        // As when a real turn is stopped or fails: what waits behind it is kept.
        let keeps = matches!(&event, WbEvent::TurnEnd { status, .. } if *status != crate::event::TurnStatus::Completed);
        self.workbench.append_from(&self.id, &self.live, event)?;
        if keeps {
            self.workbench.stop_line(&self.id)?;
        }
        if moves {
            self.workbench.refresh_status(&self.id, &self.live)?;
        }
        Ok(())
    }

    /// The agent's turn is over, and it waits for the person.
    pub fn rests(&self) -> Result<()> {
        self.live.state().turns.clear();
        self.workbench
            .change(&self.id, |record| record.summary.status = ThreadStatus::Idle)
            .map(drop)
    }

    /// The agent streams this: message `id` is `text` so far.
    pub fn streams(&self, id: &str, parent: Option<&str>, text: &str) -> Result<()> {
        let delta = Out::Delta {
            id: id.to_owned(),
            text: text.to_owned(),
            parent: parent.map(str::to_owned),
        };
        self.workbench.handle(&self.id, &self.live, delta)
    }

    /// Whatever changes the session's status waits until this is dropped, with its events in the log already.
    pub fn holds_status(&self) -> StatusHeld<'_> {
        StatusHeld(self.live.status_lock())
    }

    /// Gives the agent's run the tokens that it has in the app. They are the test's own.
    pub fn holds_tokens(&self) -> [String; 2] {
        let grant = crate::orchestra::Grant::new();
        let tokens = [grant.token.clone(), grant.send_token.clone()];
        self.live.state().grant = Some(grant);
        tokens
    }

    /// The agent runs an app action with its own tool. Answers what the tool says.
    pub async fn runs_action(&self, action: &str, args: &Value) -> Value {
        let call = Map::from_iter([("id".to_owned(), action.into()), ("args".to_owned(), args.clone())]);
        crate::orchestra::actions::call(&self.workbench, &self.id, None, "do_app_action", &call)
            .await
            .unwrap_or_default()
    }

    /// The person typed the input of the turn under way in an app of theirs, which the host names `app`.
    pub fn was_typed(&self, app: &str) {
        for turn in &mut self.live.state().turns {
            turn.setup_authority = Some(app.to_owned().into());
        }
    }

    /// The agent proposes a custom agent with its own tool, in a run that has the app's tools. Answers what the tool
    /// says.
    pub async fn proposes(&self, profile: &str) -> Value {
        self.sets_up(crate::app_actions::acp_setup::PROPOSE, json!({"profile": profile}))
            .await
    }

    /// What the agent's tool says of proposals now: how to make one, or why it cannot.
    pub async fn proposal_help(&self) -> Value {
        self.sets_up(crate::app_actions::acp_setup::HELP, json!({})).await
    }

    async fn sets_up(&self, action: &str, args: Value) -> Value {
        let grant = {
            let mut state = self.live.state();
            let grant = state.grant.get_or_insert_with(crate::orchestra::Grant::new);
            grant.toolsets.app = crate::orchestra::AppActions::Full;
            grant.choice_identity = self.workbench.inner.host.session_choice_identity();
            grant.clone()
        };
        let call = Map::from_iter([("id".to_owned(), action.into()), ("args".to_owned(), args)]);
        crate::orchestra::actions::call(&self.workbench, &self.id, Some(&grant), "do_app_action", &call)
            .await
            .unwrap_or_default()
    }

    /// The agent's run is over: what it holds is worth nothing any more.
    pub fn run_ends(&self) {
        self.live.state().grant = None;
    }

    /// The agent takes back what it asked in `request_id`.
    pub fn withdraws(&self, request_id: &str) -> Result<()> {
        let request_id = request_id.to_owned();
        self.workbench
            .handle(&self.id, &self.live, Out::Cancelled { request_id })
    }

    /// The agent takes back what it streamed of message `id`.
    pub fn takes_back(&self, id: &str) -> Result<()> {
        let draft = Out::WithdrawDraft {
            id: id.to_owned(),
            parent: None,
        };
        self.workbench.handle(&self.id, &self.live, draft)
    }
}

impl Turn {
    fn played(id: String) -> Turn {
        Turn {
            id,
            phase: TurnPhase::Active,
            seed_prompt: false,
            started: std::time::Instant::now(),
            stopping: false,
            stopped_by_person: false,
            held: None,
            editing: false,
            seq: None,
            person_input: true,
            person: true,
            setup_authority: None,
            notice: false,
            watch_turn: false,
            started_by_agent: false,
            spontaneous: false,
            parked: false,
            after_stop: false,
            waited: false,
        }
    }
}
