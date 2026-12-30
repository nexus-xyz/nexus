//! The operations the fake offers. Arguments parse into the crate's types, so a missing field gets
//! `invalid_request` with its name, as a real server answers.

use nexus_protocol::args::{
    AddSessionCardArgs, AnswerSessionPromptArgs, ConfigureSessionArgs, DeleteSessionArgs, GetTurnArgs,
    ListSessionEventsArgs, ListSessionsArgs, MessageDelivery, SendSessionMessageArgs, SessionArgs, UnwatchArgs,
    UpdateSessionArgs, WatchSessionArgs, WatchSessionsArgs,
};
use nexus_protocol::cancel_start::CancelSessionStartArgs;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Level};
use nexus_protocol::prompt_events::unfit_answers;
use nexus_protocol::turns::Decision;
use nexus_protocol::workspace::WatchSessionChangesArgs;
use nexus_session_types::limit_stop::CONTINUE;
use nexus_session_types::session_name;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::own_computer::sign_in;
use crate::queue::Message;
use crate::{FakeServer, Follows, Remembered, Session, Waiting, Watch, clock};

/// The operations the fake offers. Every other name gets `unknown_call` before any other check.
const OFFERED: &[&str] = &[
    "ping",
    "unwatch",
    "watchAccount",
    "watchMachines",
    "changeMachine",
    "watchAgents",
    "checkAgents",
    "signInAgent",
    "continueAgentSignIn",
    "changeAgent",
    "listCustomAgents",
    "reviewCustomAgent",
    "approveCustomAgent",
    "declineCustomAgent",
    "revokeCustomAgent",
    "startCustomAgent",
    "installAgent",
    "cancelAgentInstall",
    "watchSharedMemory",
    "listNotes",
    "getNote",
    "listNoteRepositories",
    "readNotesForCloud",
    "setSharedMemory",
    "addNote",
    "changeNote",
    "deleteNotes",
    "clearNotes",
    "moveNotes",
    "importNotes",
    "exportNotes",
    "listProjects",
    "watchProjects",
    "cloneProject",
    "cloneCloudProject",
    "addProject",
    "listFolders",
    "getProjectSettings",
    "searchProjectFiles",
    "updateProject",
    "removeProject",
    "ownSessionWorktrees",
    "getEngineSettings",
    "updateEngineSettings",
    "watchEngineUpdate",
    "listMcpServers",
    "changeMcpServer",
    "listSchedules",
    "watchSchedules",
    "getSchedule",
    "addSchedule",
    "updateSchedule",
    "deleteSchedule",
    "runSchedule",
    "setScheduleWebhook",
    "signInEngine",
    "signOutEngine",
    "startFreshStore",
    "listSessions",
    "watchSessions",
    "getSession",
    "listSessionEvents",
    "watchSession",
    "getTurn",
    "sendSessionMessage",
    "changeQueuedMessage",
    "interruptSession",
    "answerSessionPrompt",
    "configureSession",
    "updateSession",
    "deleteSession",
    "cancelSessionStart",
    "startFromSession",
    "finishSession",
    "addSessionCard",
    "answerSessionRequest",
    "undoSessionAction",
    "listSessionTools",
    "uploadAttachment",
    "resolveSessionStart",
    "createSession",
    "answerUiRequest",
    "listSessionFiles",
    "searchSessionFiles",
    "readSessionFile",
    "writeSessionFile",
    "deleteSessionFile",
    "readSessionOutput",
    "getSessionChanges",
    "getSessionDiff",
    "listSessionDiffs",
    "watchSessionChanges",
    "getSessionGit",
    "runSessionGit",
    "openSessionPullRequest",
    "writeSessionUpload",
    "getSessionPullRequests",
    "changeSessionPullRequests",
    "getPullRequest",
    "changePullRequest",
    "mergePullRequest",
    "watchPullRequests",
    "watchTerminals",
    "changePullRequestWatch",
    "getGitIdentity",
    "setGitIdentity",
    "draftSessionText",
    "getProjectCommands",
    "setProjectCommands",
    "changeTask",
    "readTaskOutput",
    "compactSession",
    "getSessionConnection",
    "stopSessionSetup",
    "restoreSessionFiles",
    "rewindSessionWithFiles",
    "changeSessionWorktree",
    "listTerminals",
    "openTerminal",
    "watchTerminal",
    "writeTerminal",
    "resizeTerminal",
    "closeTerminal",
    "changeTerminal",
    "listAgentInputs",
];

/// The refusals that are no first answer: the same call can go well later.
const AGAIN: &[&str] = &["invalid_request", "note_changed", "shared_memory_off"];

/// The most events in one `sessionEvents` page, and the default page of `listSessionEvents`.
const PAGE: usize = 100;

/// What a call makes happen once its answer is queued.
pub(crate) enum Effect {
    /// The first pushes of a new watch: the stored events after `after`, then `sessionLive`.
    CatchUp { sub: u32, session: String, after: u64 },
    /// The first push of a new watch on the person's organizations and projects.
    Account { sub: u32 },
    /// The first push of a new watch on the projects.
    Projects { sub: u32 },
    /// A clone ends.
    CloneEnds(String),
    /// The first push of a new watch on the person's cloud machines.
    Machines { sub: u32 },
    /// A machine changed: each watch on them hears of it.
    MachineChanged(String),
    /// The first push of a new watch on the schedules.
    Schedules { sub: u32 },
    /// The first push of a new watch on the agents.
    WatchAgents { sub: u32 },
    /// The first push of a new watch on what an update waits for.
    EngineUpdate { sub: u32 },
    /// The first push of a new watch on the notes.
    Notes { sub: u32 },
    /// The agents changed.
    Agents,
    /// The first pushes of a new watch on the list.
    List { sub: u32, filter: WatchSessionsArgs },
    /// The first push of a watch on a session's list of terminals.
    Terminals { sub: u32, session: String },
    /// The first push of a watch on every session's pull requests.
    PullRequests { sub: u32 },
    /// The session's turn stops.
    Interrupt(String),
    /// The next message that waits starts, when no turn runs.
    RunQueue(String),
    /// The session goes away, and each subscription to it ends.
    Delete { session: String },
    /// The engine stores an event.
    Store {
        session: String,
        event: Value,
        turn: Option<String>,
    },
    /// The first pushes of a watch on a session's changes.
    Changes { sub: u32, args: WatchSessionChangesArgs },
    /// A file or the last commit changed: each watch on the changes looks again.
    Changed { session: String },
    /// The first pushes of a watch on a terminal: its output after `after`.
    Terminal {
        sub: u32,
        session: String,
        terminal: String,
        after: u64,
    },
    /// A terminal writes output.
    Print {
        session: String,
        terminal: String,
        bytes: Vec<u8>,
    },
    /// A terminal ended: this is its `terminalExit`.
    Exit { session: String, exit: Value },
}

pub(crate) type Answer = Result<Value, ErrorObject>;

impl FakeServer {
    pub(crate) fn call(&mut self, name: &str, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let Some(entry) = ops::find(name).filter(|_| OFFERED.contains(&name)) else {
            return Err(unknown(name));
        };
        // Before any other check: a guest learns nothing from which check fails, and never gets the owner's answer.
        if self.guest && entry.info.level == Level::Internal {
            return Err(ErrorObject::new("owner_only", "Only the session's owner may do this."));
        }
        if self.third_party && entry.info.level == Level::Internal {
            return Err(ErrorObject::new(
                "client_scope",
                format!("{name} is for Nexus apps only."),
            ));
        }
        if let Some(session) = args.get("session").and_then(Value::as_str) {
            // A call that took the session away, sent again, still gets its first answer.
            let again = args.get("idempotencyKey").and_then(Value::as_str);
            let again = again.is_some_and(|key| self.remembered.contains_key(&(self.guest, key.to_owned())));
            if !again || self.session(session).is_ok() {
                self.shown(session)?;
            }
        }
        if !entry.info.changes_state {
            self.needs_computer(name, args)?;
            return self.read(name, args, after);
        }
        let Some(key) = args.get("idempotencyKey").and_then(Value::as_str).map(str::to_owned) else {
            let message = format!("{name} changes state: send idempotencyKey.");
            return Err(ErrorObject::new("idempotency_key_required", message).with_param("idempotencyKey"));
        };
        let mut rest = args.clone();
        if let Some(fields) = rest.as_object_mut() {
            fields.remove("idempotencyKey");
            // The notes can change between two tries of one start.
            if name == "createSession" {
                fields.remove("notes");
            }
        }
        let key = (self.guest, key);
        if let Some(seen) = self.remembered.get(&key) {
            if seen.call == name && seen.args == rest {
                return seen.answer.clone();
            }
            let error = ErrorObject::new("idempotency_key_reused", "This key went with other arguments.");
            return Err(error.with_param("idempotencyKey"));
        }
        // Not a first answer either: the person can do it again once the computer is back.
        self.needs_computer(name, args)?;
        let answer = self.change(name, args, after);
        // An answer that names a missing argument is not a first answer: the app fixes the call and sends it again.
        if !matches!(&answer, Err(error) if AGAIN.contains(&error.code.as_str())) {
            let remembered = Remembered {
                call: name.to_owned(),
                args: rest,
                answer: answer.clone(),
            };
            self.remembered.insert(key, remembered);
        }
        answer
    }

    fn read(&mut self, name: &str, args: &Value, after: &mut Vec<Effect>) -> Answer {
        match name {
            "ping" => Ok(json!({"now": self.now()})),
            "unwatch" => {
                let args: UnwatchArgs = parse(args)?;
                self.watches.remove(&args.sub);
                Ok(json!({}))
            }
            "watchAccount" => {
                let sub = self.new_sub()?;
                after.push(Effect::Account { sub });
                Ok(json!({"sub": sub}))
            }
            "watchProjects" => {
                let sub = self.new_sub()?;
                after.push(Effect::Projects { sub });
                Ok(json!({"sub": sub}))
            }
            "watchMachines" => {
                let sub = self.new_sub()?;
                after.push(Effect::Machines { sub });
                Ok(json!({"sub": sub}))
            }
            "watchAgents" => self.watch_agents(args, after),
            "checkAgents" => self.check_agents(args, after),
            "listCustomAgents" => self.list_custom_agents(),
            "reviewCustomAgent" => self.review_custom_agent(args),
            "watchSharedMemory" => self.watch_notes(args, after),
            "listNotes" | "getNote" | "listNoteRepositories" | "readNotesForCloud" => self.read_notes(name, args),
            "listSessions" => {
                let args: ListSessionsArgs = parse(args)?;
                self.has_within(&args.filter)?;
                Ok(json!({"rows": self.rows(&args.filter), "next": null}))
            }
            "watchSessions" => {
                let filter: WatchSessionsArgs = parse(args)?;
                self.has_within(&filter)?;
                let sub = self.new_sub()?;
                after.push(Effect::List { sub, filter });
                Ok(json!({"sub": sub}))
            }
            "getSession" => {
                let args: SessionArgs = parse(args)?;
                let session = self.session(&args.session)?;
                let mut answer = json!({
                    "row": session.row(), "prompts": session.prompts(), "turn": session.current(),
                    "requests": session.asks.requests(), "actions": session.asks.actions(),
                });
                if let Some(first) = session.first_message() {
                    answer["firstMessage"] = first.clone();
                }
                Ok(answer)
            }
            "listSessionEvents" => {
                let args: ListSessionEventsArgs = parse(args)?;
                let session = self.session(&args.session)?;
                let from = within(args.after.0, session.head())?;
                let limit = args.limit.map_or(PAGE, |limit| limit as usize);
                let events: Vec<&Value> = session.events.iter().skip(from as usize).take(limit).collect();
                Ok(json!({"events": events, "head": session.head()}))
            }
            "watchSession" => {
                let args: WatchSessionArgs = parse(args)?;
                let head = self.session(&args.session)?.head();
                let from = within(args.after.0, head)?;
                let sub = self.new_sub()?;
                after.push(Effect::CatchUp {
                    sub,
                    session: args.session,
                    after: from,
                });
                Ok(json!({"sub": sub, "head": head}))
            }
            "getTurn" => {
                let args: GetTurnArgs = parse(args)?;
                self.turn_page(&args.session, &args.turn, args.offset.unwrap_or(0))
            }
            "listProjects" => self.list_projects(args),
            "signInEngine" => sign_in(args),
            "signOutEngine" | "startFreshStore" => Ok(json!({})),
            "listSessionTools" => self.list_tools(args),
            "resolveSessionStart" => self.resolve_start(args),
            "answerUiRequest" => self.answer_request(args, after),
            "getSessionPullRequests" => self.pull_requests(args),
            "getPullRequest" => self.pull_request(args),
            "getGitIdentity" => self.git_identity(args),
            "draftSessionText" => self.draft_text(args),
            "watchTerminals" => {
                let args: SessionArgs = parse(args)?;
                self.session(&args.session)?;
                let sub = self.new_sub()?;
                after.push(Effect::Terminals {
                    sub,
                    session: args.session,
                });
                Ok(json!({"sub": sub}))
            }
            "watchPullRequests" => {
                let sub = self.new_sub()?;
                after.push(Effect::PullRequests { sub });
                Ok(json!({"sub": sub}))
            }
            "getProjectCommands" => self.commands(args),
            "readTaskOutput" => self.task_output(args),
            "getSessionConnection" => self.session_connection(args),
            "listFolders" => self.list_folders(args),
            "getProjectSettings" => self.project_settings(args),
            "searchProjectFiles" => self.search_project_files(args),
            "getEngineSettings" => self.engine_settings(args),
            "listMcpServers" => self.mcp_servers(args),
            "listSchedules" => self.list_schedules(args),
            "getSchedule" => self.get_schedule(args),
            "setScheduleWebhook" => self.set_webhook(args),
            "watchEngineUpdate" => {
                let sub = self.new_sub()?;
                after.push(Effect::EngineUpdate { sub });
                Ok(json!({"sub": sub}))
            }
            "watchSchedules" => {
                let sub = self.new_sub()?;
                after.push(Effect::Schedules { sub });
                Ok(json!({"sub": sub}))
            }
            _ => self.read_workspace(name, args, after),
        }
    }

    fn change(&mut self, name: &str, args: &Value, after: &mut Vec<Effect>) -> Answer {
        match name {
            "sendSessionMessage" => {
                let args: SendSessionMessageArgs = parse(args)?;
                if self.session(&args.session)?.row["kind"] != "chat" {
                    let param = args.team.as_ref().map(|_| "team");
                    if let Some(param) = param.or(args.web_search.map(|_| "webSearch")) {
                        let error = ErrorObject::new("invalid_request", format!("Only a chat takes {param}."));
                        return Err(error.with_param(param));
                    }
                }
                if matches!(args.delivery, Some(MessageDelivery::Other(_))) {
                    let error = ErrorObject::new("invalid_request", "A message steers the running turn, or waits.");
                    return Err(error.with_param("delivery"));
                }
                let given = self.given_turn(args.turn)?;
                let id = given.unwrap_or_else(|| format!("tu_{}", self.turn_counter));
                let now = self.now();
                let session = self.session_mut(&args.session)?;
                session.row.insert("actedAt".into(), now.into());
                session.row.remove("limited");
                session.unsettle();
                session.go_on();
                let busy = session.running.is_some() || session.offline();
                if args.delivery == Some(MessageDelivery::Steer)
                    && !session.offline()
                    && session.steers()
                    && let Some(turn) = session.running.clone()
                {
                    session.joined.insert(id.clone(), turn.clone());
                    self.turn_counter += 1;
                    after.push(Effect::Store {
                        session: args.session,
                        event: json!({"kind": "user", "text": args.text}),
                        turn: Some(turn),
                    });
                    return Ok(json!({"turn": id, "queued": false}));
                }
                session.turns.insert(id.clone(), json!({"id": id, "state": "queued"}));
                self.turn_counter += 1;
                if busy {
                    let session = self.session_mut(&args.session)?;
                    session.queue.push(Message {
                        id: id.clone(),
                        text: args.text,
                        by_person: false,
                        by_end: false,
                    });
                    return Ok(json!({"turn": id, "queued": true, "position": session.queue.len()}));
                }
                after.push(Effect::Store {
                    session: args.session.clone(),
                    event: json!({"kind": "user", "text": args.text}),
                    turn: None,
                });
                after.push(Effect::Store {
                    session: args.session,
                    event: json!({"kind": "turnStart", "turnId": id}),
                    turn: Some(id.clone()),
                });
                Ok(json!({"turn": id, "queued": false}))
            }
            "setSharedMemory" | "addNote" | "changeNote" | "deleteNotes" | "clearNotes" | "moveNotes"
            | "importNotes" | "exportNotes" => self.change_notes(name, args),
            "changeTask" => self.change_task(args),
            "compactSession" => self.compact(args),
            "stopSessionSetup" => self.stop_setup(args),
            "restoreSessionFiles" => self.restore_files(args, after),
            "rewindSessionWithFiles" => self.rewind_with_files(args, after),
            "changeSessionWorktree" => self.change_worktree(args),
            "changeQueuedMessage" => self.change_queued(args, after),
            "interruptSession" => self.stop_turn(args, after),
            "addSessionCard" => {
                let args: AddSessionCardArgs = parse(args)?;
                self.session(&args.session)?;
                let event = serde_json::to_value(args.card).unwrap_or_default();
                if !matches!(event["kind"].as_str(), Some("voiceCall" | "receipt")) {
                    let refusal = ErrorObject::new("invalid_request", "Only a voice call or a receipt can be added.");
                    return Err(refusal.with_param("card"));
                }
                after.push(Effect::Store {
                    session: args.session,
                    event,
                    turn: None,
                });
                Ok(json!({}))
            }
            "answerSessionRequest" => self.answer_asked(args, after),
            "undoSessionAction" => self.undo_action(args),
            "answerSessionPrompt" => {
                let args: AnswerSessionPromptArgs = parse(args)?;
                let session = self.session(&args.session)?;
                let Some(at) = session.prompts.iter().position(|(id, _)| *id == args.request_id) else {
                    let message = format!("Prompt {} is not open.", args.request_id);
                    return Err(ErrorObject::new("prompt_not_open", message).with_param("requestId"));
                };
                if args.answers.is_some() && args.decision != Decision::Allow {
                    let error = ErrorObject::new("invalid_request", "Only an allowed prompt has answers.");
                    return Err(error.with_param("answers"));
                }
                let input = session
                    .events
                    .iter()
                    .rev()
                    .map(|stored| &stored["event"])
                    .find(|event| event["kind"] == "approval" && event["requestId"] == args.request_id.as_str());
                let input = input.map_or(&Value::Null, |event| &event["input"]);
                if let Some(reason) = args.answers.as_ref().and_then(|given| unfit_answers(input, given)) {
                    return Err(ErrorObject::new("invalid_request", reason).with_param("answers"));
                }
                if let Some(feature) = session.prompts[at].1["feature"].as_str() {
                    self.must_offer(feature)?;
                    if args.decision != Decision::Deny {
                        let error =
                            ErrorObject::new("invalid_request", "Answer this prompt with answerUiRequest, or deny.");
                        return Err(error.with_param("decision"));
                    }
                    self.forget_requests(|_, id| id == args.request_id);
                }
                self.session_mut(&args.session)?.prompts.remove(at);
                let event = json!({
                    "kind": "approvalResolved",
                    "requestId": args.request_id,
                    "decision": args.decision,
                    "message": args.message,
                });
                after.push(Effect::Store {
                    session: args.session,
                    event,
                    turn: None,
                });
                Ok(json!({}))
            }
            "configureSession" => {
                let args: ConfigureSessionArgs = parse(args)?;
                let session = self.session_mut(&args.session)?;
                if args.via.is_some() && args.agent.is_none() {
                    let error = ErrorObject::new("invalid_request", "Who pays changes only with the agent.");
                    return Err(error.with_param("via"));
                }
                let now = session.row.get("agent").and_then(Value::as_str);
                let changes = args.agent.as_deref().is_some_and(|agent| Some(agent) != now);
                if changes && args.expected_agent.is_some() && args.expected_agent.as_deref() != now {
                    let error = ErrorObject::new("invalid_request", "The session has another agent now.");
                    return Err(error.with_param("expectedAgent"));
                }
                if let Some(fast) = args.fast {
                    if session.row.contains_key("fast") {
                        session.row.insert("fast".into(), fast.into());
                    } else if fast {
                        let error = ErrorObject::new("invalid_request", "This session cannot have fast mode.");
                        return Err(error.with_param("fast"));
                    }
                }
                if let Some(model) = args.model {
                    let model = Some(model).filter(|model| !model.is_empty());
                    session.row.insert("model".into(), model.into());
                }
                for (field, value) in [("agent", args.agent), ("effort", args.effort), ("mode", args.mode)] {
                    if let Some(value) = value {
                        session.row.insert(field.into(), value.into());
                    }
                }
                if session.row.get("effort").is_some_and(|effort| effort == "") {
                    session.row.remove("effort");
                }
                Ok(json!({"row": session.row()}))
            }
            "updateSession" => {
                let args: UpdateSessionArgs = parse(args)?;
                let now = self.now();
                if let Some(name) = args.name.as_deref().filter(|name| !name.is_empty()) {
                    self.check_name(name, &args.session)?;
                }
                let session = self.session_mut(&args.session)?;
                if args.continue_at_reset == Some(true)
                    && session
                        .row
                        .get("limited")
                        .is_none_or(|limited| limited["resetsAt"].is_null())
                {
                    let message = "This session is not waiting for a plan's usage limit to reset.";
                    return Err(ErrorObject::new("invalid_request", message).with_param("continueAtReset"));
                }
                if args
                    .snoozed_until
                    .as_ref()
                    .is_some_and(|until| !clock::is_time(&until.0))
                {
                    let error = ErrorObject::new("invalid_request", "snoozedUntil is a time, as RFC 3339 writes it.");
                    return Err(error.with_param("snoozedUntil"));
                }
                if let Some(title) = args.title.filter(|title| !title.trim().is_empty()) {
                    session.row.insert("title".into(), title.trim().into());
                }
                if let Some(archived) = args.archived {
                    session.row.insert("archived".into(), archived.into());
                }
                // A row with no name in it stands for an older server's, which ignores this.
                if let Some(name) = args.name.filter(|_| session.row.contains_key("name")) {
                    session.row.insert("name".into(), name.into());
                }
                if let (Some(on), Some(limited)) = (args.continue_at_reset, session.row.get_mut("limited")) {
                    limited["scheduled"] = on.into();
                }
                // It rests now, so it does not go on by itself when the limit resets.
                if args.archived == Some(true) || args.settled == Some(true) {
                    session.row.remove("limited");
                }
                if let Some(listing) = session.listing() {
                    if let Some(pinned) = args.pinned {
                        listing.insert("pinned".into(), pinned.into());
                    }
                    if let Some(settled) = args.settled {
                        listing.insert("settled".into(), settled.into());
                    }
                    if let Some(until) = args.snoozed_until {
                        // Both are UTC, so the text up to the second compares as the times do.
                        if until.0[..19] > now[..19] {
                            listing.insert("snoozedUntil".into(), until.0.into());
                        } else {
                            listing.remove("snoozedUntil");
                        }
                    }
                }
                Ok(json!({"row": session.row()}))
            }
            "deleteSession" => {
                let args: DeleteSessionArgs = parse(args)?;
                self.session(&args.session)?;
                after.push(Effect::Delete { session: args.session });
                Ok(json!({}))
            }
            "cancelSessionStart" => {
                let CancelSessionStartArgs { session, .. } = parse(args)?;
                if !self.session(&session)?.starts() {
                    return Err(ErrorObject::new("session_started", "This session has started."));
                }
                after.push(Effect::Delete { session });
                Ok(json!({}))
            }
            "startFromSession" => self.start_from(args, after),
            "finishSession" => self.finish(args, after),
            "cloneProject" => self.clone_project(args, after),
            "cloneCloudProject" => self.clone_cloud_project(args, after),
            "addProject" => self.add_project(args),
            "changeMachine" => self.change_machine(args, after),
            "signInAgent" => self.sign_in_agent(args, after),
            "continueAgentSignIn" => self.continue_sign_in(args, after),
            "installAgent" => self.install_agent(args, after),
            "cancelAgentInstall" => self.cancel_install(args, after),
            "changeAgent" => self.change_agent(args, after),
            "approveCustomAgent" => self.approve_custom_agent(args),
            "declineCustomAgent" => self.decline_custom_agent(args),
            "revokeCustomAgent" => self.revoke_custom_agent(args),
            "startCustomAgent" => self.start_custom_agent(args, after),
            "updateProject" => self.update_project(args),
            "updateEngineSettings" => self.update_engine_settings(args),
            "changeMcpServer" => self.change_mcp_server(args),
            "removeProject" => self.remove_project(args),
            "ownSessionWorktrees" => self.own_session_worktrees(args),
            "addSchedule" => self.add_schedule(args),
            "updateSchedule" => self.update_schedule(args),
            "deleteSchedule" => self.delete_schedule(args),
            "runSchedule" => self.run_schedule(args, after),
            "uploadAttachment" => self.upload(args),
            "createSession" => self.create_session(args, after),
            "writeSessionUpload" => self.write_upload(args, after),
            "changeSessionPullRequests" => self.change_pull_requests(args),
            "changePullRequest" => self.change_pull_request(args),
            "mergePullRequest" => self.merge_pull_request(args),
            "setGitIdentity" => self.set_git_identity(args),
            "changePullRequestWatch" => self.change_pull_request_watch(args),
            "setProjectCommands" => self.set_commands(args),
            _ => self.change_workspace(name, args, after),
        }
    }

    /// The next subscription's number, when the connection may have one more.
    pub(crate) fn new_sub(&mut self) -> Result<u32, ErrorObject> {
        if self.watches.len() >= self.limits.subscriptions.unwrap_or(u32::MAX) as usize {
            return Err(ErrorObject::new("subscription_limit", "Too many subscriptions."));
        }
        self.next_sub += 1;
        Ok(self.next_sub - 1)
    }

    /// Refuses a name that is none, or that a session other than `own` has.
    fn check_name(&self, name: &str, own: &str) -> Result<(), ErrorObject> {
        session_name::check(name).map_err(|message| ErrorObject::new("invalid_request", message).with_param("name"))?;
        let holds = |row: &Value| row["name"].as_str().is_some_and(|held| held.eq_ignore_ascii_case(name));
        let taken = self
            .sessions
            .iter()
            .any(|(id, session)| id != own && holds(&session.row()));
        if taken {
            return Err(
                ErrorObject::new("name_taken", format!("{name} is another session's name.")).with_param("name"),
            );
        }
        Ok(())
    }

    /// Continues each session whose plan's usage limit has reset, when it is set to: with the message a person would
    /// send. No person did, so `actedAt` stays.
    pub(crate) fn continue_at_resets(&mut self) {
        let now = self.now();
        // Both are UTC, so the text up to the second compares as the times do.
        let due = |row: &Value| {
            let at = row["limited"]["resetsAt"].as_str().and_then(|at| at.get(..19));
            row["limited"]["scheduled"] == true && at.is_some_and(|at| at <= &now[..19])
        };
        let sessions = self.sessions.iter().filter(|(_, session)| due(&session.row()));
        for id in sessions.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            let turn = format!("tu_{}", self.turn_counter);
            self.turn_counter += 1;
            if let Ok(session) = self.session_mut(&id) {
                session.row.remove("limited");
            }
            let _ = self.store(&id, json!({"kind": "user", "text": CONTINUE}), None);
            let _ = self.store(&id, json!({"kind": "turnStart", "turnId": turn}), Some(turn));
        }
    }

    /// A turn as `getTurn` answers it, with one page of its result's text from `offset`, in UTF-16 units.
    pub(crate) fn turn_page(&self, session: &str, turn: &str, offset: u32) -> Answer {
        let mut turn = self.session(session)?.turn(turn).ok_or_else(|| {
            ErrorObject::new("turn_not_found", format!("No turn {turn} in this session.")).with_param("turn")
        })?;
        if let Some(text) = turn.pointer("/result/text").and_then(Value::as_str) {
            let units: Vec<u16> = text.encode_utf16().collect();
            // The second half of a surrogate pair: a page neither starts nor ends before it.
            let inside = |at: usize| units.get(at).is_some_and(|unit| (0xDC00..0xE000).contains(unit));
            let page = self.limits.turn_text_units.unwrap_or(u32::MAX) as usize;
            let start = offset as usize;
            if start > units.len() || inside(start) {
                let error = ErrorObject::new("invalid_request", "offset is not a nextOffset of this text.");
                return Err(error.with_param("offset"));
            }
            let mut end = start.saturating_add(page).min(units.len());
            if inside(end) {
                // Never an empty page: a limit of one unit still gives the whole character.
                end = if end - start > 1 { end - 1 } else { end + 1 };
            }
            let next = (end < units.len()).then_some(end);
            turn["result"]["text"] = String::from_utf16_lossy(&units[start..end]).into();
            turn["result"]["textLength"] = units.len().into();
            turn["result"]["nextOffset"] = next.into();
        }
        Ok(turn)
    }

    /// Holds a `getTurn` with `waitMs` while its turn is queued or running. False: answer it now.
    pub(crate) fn wait_for_turn(&mut self, id: u64, args: &Value) -> bool {
        let Ok(args) = parse::<GetTurnArgs>(args) else {
            return false;
        };
        let wait = args.wait_ms.unwrap_or(0).min(self.limits.turn_wait_ms.unwrap_or(0));
        let running = self
            .session(&args.session)
            .ok()
            .and_then(|session| session.turn(&args.turn))
            .is_some_and(|turn| turn["state"] == "queued" || turn["state"] == "running");
        if wait == 0 || !running {
            return false;
        }
        self.waits.push(Waiting {
            id,
            session: args.session,
            turn: args.turn,
            offset: args.offset.unwrap_or(0),
            deadline: self.clock + u64::from(wait),
        });
        true
    }

    pub(crate) fn run(&mut self, effect: Effect) {
        match effect {
            Effect::CatchUp { sub, session, after } => {
                let queue = self.session(&session).map_or(Value::Null, Session::queue);
                let asks = self
                    .session(&session)
                    .map(|state| state.asks.clone())
                    .unwrap_or_default();
                let asks = (asks.requests(), asks.actions());
                self.watches.insert(
                    sub,
                    Watch {
                        session: session.clone(),
                        follows: Follows::Events {
                            queue: queue.clone(),
                            asks: asks.clone(),
                        },
                        read: after,
                    },
                );
                let Ok(state) = self.session(&session) else {
                    return;
                };
                let pages: Vec<Vec<Value>> = state.events[after as usize..]
                    .chunks(PAGE)
                    .map(<[Value]>::to_vec)
                    .collect();
                let mut live = json!({
                    "session": session,
                    "head": state.head(),
                    "partials": state.partials(),
                    "prompts": state.prompts(),
                    "turn": state.current(),
                    "queue": queue,
                    "requests": asks.0,
                    "actions": asks.1,
                });
                if let Some(first) = state.first_message() {
                    live["firstMessage"] = first.clone();
                }
                for page in pages {
                    let seq = page.last().and_then(|event| event.get("seq")).and_then(Value::as_u64);
                    let frame =
                        json!({"event": "sessionEvents", "sub": sub, "payload": {"session": session, "events": page}});
                    self.push(frame, Some(sub), seq);
                }
                self.push(
                    json!({"event": "sessionLive", "sub": sub, "payload": live}),
                    Some(sub),
                    None,
                );
            }
            Effect::Account { sub } => self.start_account(sub),
            Effect::Projects { sub } => self.start_projects(sub),
            Effect::CloneEnds(id) => self.clone_ends(&id),
            Effect::Machines { sub } => self.start_machines(sub),
            Effect::MachineChanged(machine) => self.tell_machine(&machine),
            Effect::Schedules { sub } => self.start_schedules(sub),
            Effect::WatchAgents { sub } => self.start_agents(sub),
            Effect::EngineUpdate { sub } => self.start_engine_update(sub),
            Effect::Notes { sub } => self.start_notes(sub),
            Effect::Agents => self.tell_agents(),
            Effect::List { sub, filter } => self.start_list(sub, filter),
            Effect::Terminals { sub, session } => self.start_terminals(sub, session),
            Effect::PullRequests { sub } => self.start_pull_requests(sub),
            Effect::Interrupt(session) => self.interrupt(&session),
            Effect::RunQueue(session) => self.run_queue(&session),
            Effect::Delete { session } => {
                self.sessions.remove(&session);
                self.forget_requests(|of, _| of == session);
                let error = ErrorObject::new("session_deleted", format!("Session {session} was deleted."));
                self.end_watches(&session, |_| true, &error);
            }
            Effect::Store { session, event, turn } => {
                let _ = self.store(&session, event, turn);
            }
            Effect::Changes { sub, args } => self.start_changes(sub, args),
            Effect::Changed { session } => self.changed(&session),
            Effect::Terminal {
                sub,
                session,
                terminal,
                after,
            } => self.start_terminal(sub, session, &terminal, after),
            Effect::Print {
                session,
                terminal,
                bytes,
            } => self.print(&session, &terminal, &bytes),
            Effect::Exit { session, exit } => self.exited(&session, &exit),
        }
    }
}

pub(crate) fn unknown(name: &str) -> ErrorObject {
    ErrorObject::new("unknown_call", format!("The fake server does not offer {name}."))
}

/// `after`, when the session has it. Above the last seq: `seq_ahead`.
fn within(after: u64, head: u64) -> Result<u64, ErrorObject> {
    if after > head {
        let message = format!("after is past the last seq, {head}.");
        return Err(ErrorObject::new("seq_ahead", message).with_param("after"));
    }
    Ok(after)
}

/// Parses arguments. A missing field gets `invalid_request` naming it.
pub(crate) fn parse<T: DeserializeOwned>(args: &Value) -> Result<T, ErrorObject> {
    serde_json::from_value(args.clone()).map_err(|error| {
        let message = error.to_string();
        let refusal = ErrorObject::new("invalid_request", message.clone());
        match message
            .split('`')
            .nth(1)
            .filter(|_| message.starts_with("missing field"))
        {
            Some(field) => refusal.with_param(field),
            None => refusal,
        }
    })
}
