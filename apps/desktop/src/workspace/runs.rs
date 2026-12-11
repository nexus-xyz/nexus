//! Where a Code session's commands go: this computer's runner (`code_run.rs`), or the server the session or project is
//! on (`machines.rs`). A server takes the same `wb_*` calls, with the same arguments,
//! relayed through `machine_call`. What a server's command reports comes back to the window as the runner's events do, so a new
//! session opens and a failure shows the same way.

use crate::workspace::gateway_access::AccountApp;
use std::{path::PathBuf, rc::Rc};

use futures::channel::mpsc::UnboundedSender;
use futures::channel::oneshot;
use futures::future::{BoxFuture, FutureExt};
use gpui_kit::{App, AppContext as _, Context, Window};
use nexus_workbench::api::{CreateArgs, UpdateArgs, WorktreeArgs};
use nexus_workbench::event::{Decision, Effort, PermissionMode, ThreadSummary};
use nexus_workbench::{GitState, draft};
use serde_json::{Map, Value, json};

use super::{Auth, View, Workspace, inbox_marks, read_only};
use crate::code::CodeStore;
use crate::code_run::{CodeEvent, CodeRunner, NewSession};
use crate::machines::Machines;

/// How long `Runs::call` waits for a command's answer.
const CALL_LIMIT: std::time::Duration = std::time::Duration::from_secs(25);

/// How a command's answer came back.
enum Settled {
    Answered(Result<Value, String>),
    /// The other side dropped the answer.
    Lost,
    /// Past the wait's limit.
    TimedOut,
}

/// What `then` makes of `read`'s answer. An answer already in (an unknown machine, a refused call) goes to `then` here,
/// on the caller's thread. Only an answer still on its way waits on the `nexus-code` runtime, up to `limit`.
///
/// The hop matters in tests: fixtures answer at once, and their callers run on GPUI's test scheduler. A wake from a
/// runtime thread fails the test with "Your test is not deterministic" whenever the caller polled first.
fn settle<T: Send + 'static>(
    mut read: oneshot::Receiver<Result<Value, String>>,
    limit: Option<std::time::Duration>,
    then: impl FnOnce(Settled) -> T + Send + 'static,
) -> oneshot::Receiver<T> {
    let (send, receive) = oneshot::channel();
    match read.try_recv() {
        Ok(Some(answer)) => {
            let _ = send.send(then(Settled::Answered(answer)));
        }
        Err(oneshot::Canceled) => {
            let _ = send.send(then(Settled::Lost));
        }
        Ok(None) => {
            crate::code_run::runtime().spawn(async move {
                let answer = match limit {
                    Some(limit) => match tokio::time::timeout(limit, read).await {
                        Ok(Ok(answer)) => Settled::Answered(answer),
                        Ok(Err(_)) => Settled::Lost,
                        Err(_) => Settled::TimedOut,
                    },
                    None => match read.await {
                        Ok(answer) => Settled::Answered(answer),
                        Err(_) => Settled::Lost,
                    },
                };
                let _ = send.send(then(answer));
            });
        }
    }
    receive
}

/// What `then` makes of `read`'s answer, awaited by the caller with no runtime hop and no limit. A caller that awaits the
/// answer itself needs no runtime: in tests, a fixture that answers later wakes the caller from the test's own thread.
fn settle_here<T: Send + 'static>(
    read: oneshot::Receiver<Result<Value, String>>,
    then: impl FnOnce(Settled) -> T + Send + 'static,
) -> BoxFuture<'static, T> {
    async move {
        then(match read.await {
            Ok(answer) => Settled::Answered(answer),
            Err(_) => Settled::Lost,
        })
    }
    .boxed()
}

/// The original store or machine, independently of the runner/UI entity that is attached now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum Source {
    Local { data: PathBuf, scope: String },
    Machine(String),
}

/// A session's or a project's commands.
#[derive(Clone)]
pub(crate) enum Runs {
    Here(Rc<CodeRunner>),
    There(Relay),
}

#[cfg(test)]
type FixtureCall =
    std::sync::Arc<dyn Fn(&'static str, Value) -> oneshot::Receiver<Result<Value, String>> + Send + Sync>;

/// A server's commands, and where their results go.
#[derive(Clone)]
pub(crate) struct Relay {
    #[cfg(test)]
    calls: Option<FixtureCall>,
    #[cfg(test)]
    source: Option<Source>,
    machine: String,
    machines: std::sync::Arc<Machines>,
    events: UnboundedSender<CodeEvent>,
}

impl Workspace {
    /// The commands for session or project `id`: its server's, else this computer's runner (None while the Nexus app
    /// holds this computer's sessions).
    pub(super) fn runs(&self, id: &str) -> Option<Runs> {
        #[cfg(test)]
        if let Some(runs) = self.code_state.run_fixtures.get(id) {
            return Some(runs.clone());
        }
        if self.is_local() {
            return self.runner.clone().map(Runs::Here);
        }
        let machines = crate::machines::get();
        match machines.machine_of(id) {
            Some(machine) => Some(Runs::There(Relay {
                #[cfg(test)]
                calls: None,
                #[cfg(test)]
                source: None,
                machine,
                machines,
                events: self.relay.clone(),
            })),
            None => self.runner.clone().map(Runs::Here),
        }
    }

    /// A notification's "Allow once" (`notify::ALLOW`): allows `request_id` of `thread_id` once, as its card's Allow
    /// does. False when this window has no commands for it (the Nexus app holds this computer's sessions).
    pub fn allow_notified(&self, thread_id: &str, request_id: &str) -> bool {
        let Some(runs) = self.runs(thread_id) else {
            return false;
        };
        runs.approve(
            thread_id.to_string(),
            request_id.to_string(),
            Decision::Allow,
            None,
            None,
            None,
        );
        true
    }
}

impl Relay {
    /// `call` with `args` on the server; its answer goes to `then` on the runtime, and a failure to the window.
    fn run(&self, call: &'static str, args: Value, then: impl FnOnce(Value) -> Option<CodeEvent> + Send + 'static) {
        let answered = self.request(call, args);
        let events = self.events.clone();
        let _ = settle(answered, None, move |answer| {
            let event = match answer {
                Settled::Answered(Ok(value)) => then(value).unwrap_or(CodeEvent::Changed),
                Settled::Answered(Err(error)) => CodeEvent::Failed(crate::machine_view::plain_error(&error)),
                Settled::Lost | Settled::TimedOut => CodeEvent::Failed("The server's answer was lost.".into()),
            };
            let _ = events.unbounded_send(event);
        });
    }

    /// `call` with `args` on the server, or on the test's fixture transport when it has one.
    fn request(&self, call: &'static str, args: Value) -> oneshot::Receiver<Result<Value, String>> {
        #[cfg(test)]
        if let Some(calls) = &self.calls {
            return calls(call, args);
        }
        self.machines.call(&self.machine, call, args)
    }

    fn on_thread(&self, call: &'static str, thread_id: String) {
        self.run(call, json!({ "threadId": thread_id }), |_| None);
    }
}

impl Runs {
    pub(in crate::workspace) fn source_guard(&self) -> crate::side::browser::agent::Guard {
        match self {
            Self::Here(runner) => runner.source_guard(),
            Self::There(relay) => {
                #[cfg(test)]
                if matches!(relay.source, Some(Source::Local { .. })) {
                    return std::sync::Arc::new(|| true); // Immutable, per-instance deferred local fixture.
                }
                let _ = relay;
                std::sync::Arc::new(|| false) // Remote sources cannot authorize local CEF ownership.
            }
        }
    }
    /// The authoritative source locator; never substitute a local runner for a retained remote session.
    pub(in crate::workspace) fn source(&self) -> Source {
        match self {
            Self::Here(runner) => {
                let (data, scope) = runner.store_source();
                Source::Local { data, scope }
            }
            Self::There(relay) => {
                #[cfg(test)]
                if let Some(source) = &relay.source {
                    return source.clone();
                }
                Source::Machine(relay.machine.clone())
            }
        }
    }

    #[cfg(test)]
    pub(in crate::workspace) fn isolated() -> Self {
        let (events, _) = futures::channel::mpsc::unbounded();
        Self::There(Relay {
            calls: None,
            source: None,
            machine: "side-chat-fixture".into(),
            machines: super::machine_source::MachineSource::isolated().machines,
            events,
        })
    }

    #[cfg(test)]
    pub(in crate::workspace) fn deferred(machine: &str, calls: FixtureCall) -> Self {
        Self::deferred_source(Source::Machine(machine.into()), calls)
    }

    /// Instance-local deferred transport: never replaces process-global machine/runner behavior.
    #[cfg(test)]
    pub(in crate::workspace) fn deferred_source(source: Source, calls: FixtureCall) -> Self {
        let (events, _) = futures::channel::mpsc::unbounded();
        let machine = match &source {
            Source::Machine(id) => id.clone(),
            Source::Local { .. } => "fixture-local".into(),
        };
        Self::There(Relay {
            machine,
            machines: super::machine_source::MachineSource::isolated().machines,
            events,
            calls: Some(calls),
            source: Some(source),
        })
    }

    /// The same validated workbench command on a local, service, SSH or cloud session.
    pub fn call(&self, name: &'static str, args: Value) -> oneshot::Receiver<Result<Value, String>> {
        #[cfg(test)]
        if let Runs::There(relay) = self
            && let Some(calls) = &relay.calls
        {
            return calls(name, args);
        }
        let read = match self {
            Runs::Here(runner) => runner.git(move |api| async move { api.call(name, args).await }),
            Runs::There(relay) => relay.machines.call(&relay.machine, name, args),
        };
        settle(read, Some(CALL_LIMIT), |answer| match answer {
            Settled::Answered(result) => result,
            Settled::Lost => Err("The command's answer was lost. Read the current state before retrying.".into()),
            Settled::TimedOut => Err("The command timed out. Read the current state before retrying.".into()),
        })
    }

    /// Send a message (`CodeRunner::send`): `queued` waits for the running turn to end rather than joining it.
    pub fn send(&self, thread_id: String, text: String, attachments: crate::attachments::Draft, queued: bool) {
        match self {
            Runs::Here(runner) => runner.send(thread_id, text, attachments, queued),
            Runs::There(relay) => {
                let (relay, events) = (relay.clone(), relay.events.clone());
                let mut place = crate::outbox::join(&thread_id);
                crate::code_run::runtime().spawn(async move {
                    place.wait().await;
                    let sent = async {
                        let files = relay.machines.upload(&relay.machine, &thread_id, &attachments).await?;
                        let images = crate::attachments::session_images(&attachments);
                        // An older host must refuse files rather than take the text and drop them (`relayedCall`).
                        let call = if files.is_empty() { "wb_send" } else { "wb_send_files" };
                        let mut args = json!({ "threadId": thread_id, "text": text, "images": images, "files": files });
                        // Only when set: an older host ignores it, and the message joins the turn.
                        if queued {
                            args["queued"] = Value::Bool(true);
                        }
                        relay
                            .request(call, args)
                            .await
                            .map_err(|_| "The server's answer was lost.".to_string())?
                    };
                    let event = match sent.await {
                        Ok(_) => CodeEvent::Changed,
                        Err(error) => CodeEvent::Unsent {
                            thread_id,
                            text,
                            attachments,
                            error: crate::machine_view::plain_error(&error),
                        },
                    };
                    let _ = events.unbounded_send(event);
                });
            }
        }
    }

    /// Commit everything that changed in the session's folder as `message`: here, or on its server (`wb_commit`, the
    /// server's own git identity).
    pub fn commit(
        &self,
        thread_id: String,
        repo: Option<String>,
        message: String,
    ) -> oneshot::Receiver<Result<GitState, String>> {
        let relay = match self {
            Runs::Here(runner) => return runner.commit(thread_id, repo, message),
            Runs::There(relay) => relay,
        };
        let args = json!({ "threadId": thread_id, "repo": repo, "message": message, "push": false });
        let committed = relay.machines.call(&relay.machine, "wb_commit", args);
        settle(committed, None, |answer| match answer {
            Settled::Answered(Ok(value)) => {
                serde_json::from_value::<GitState>(value).map_err(|error| error.to_string())
            }
            Settled::Answered(Err(error)) => Err(crate::machine_view::plain_error(&error)),
            Settled::Lost | Settled::TimedOut => Err("The server's answer was lost.".into()),
        })
    }

    /// What "Write it" drafts from (`wb_draft_context`): the change in the session's folder, or `repo` inside it, read
    /// here or on its server. The Gateway call is this computer's (`write_it.rs`): a server has no token.
    pub fn draft_context(
        &self,
        thread_id: String,
        repo: Option<String>,
        kind: draft::Kind,
    ) -> oneshot::Receiver<Result<draft::Context, String>> {
        let relay = match self {
            Runs::Here(runner) => {
                return runner
                    .git(move |api| async move { api.draft_context(&thread_id, repo.as_deref(), kind).await });
            }
            Runs::There(relay) => relay,
        };
        let args = json!({ "threadId": thread_id, "repo": repo, "kind": kind });
        let read = relay.machines.call(&relay.machine, "wb_draft_context", args);
        settle(read, None, |answer| match answer {
            Settled::Answered(Ok(value)) => {
                serde_json::from_value::<draft::Context>(value).map_err(|error| error.to_string())
            }
            Settled::Answered(Err(error)) => Err(crate::machine_view::plain_error(&error)),
            Settled::Lost | Settled::TimedOut => Err("The server's answer was lost.".into()),
        })
    }

    pub fn interrupt(&self, thread_id: String) {
        match self {
            Runs::Here(runner) => runner.interrupt(thread_id),
            Runs::There(relay) => relay.on_thread("wb_interrupt", thread_id),
        }
    }

    /// Stop the running turn of a session on a server or a cloud machine, and how the call ended: `None` on this
    /// computer, where the runner stops it at once. A sleeping cloud machine wakes first, so the answer can take minutes.
    /// An answer is not the turn's end: the session's list says when it stopped (`code_stop.rs`).
    pub(in crate::workspace) fn interrupt_answered(
        &self,
        thread_id: String,
    ) -> Option<BoxFuture<'static, Result<(), String>>> {
        let Runs::There(relay) = self else {
            return None;
        };
        let read = relay.request("wb_interrupt", json!({ "threadId": thread_id }));
        Some(settle_here(read, |answer| match answer {
            Settled::Answered(Ok(_)) => Ok(()),
            Settled::Answered(Err(error)) => Err(crate::machine_view::plain_error(&error)),
            Settled::Lost | Settled::TimedOut => Err("The server's answer was lost.".into()),
        }))
    }

    /// Only a frozen local browser owner can use this retained Stop path.
    pub(in crate::workspace) fn interrupt_guarded(&self, thread_id: String, valid: crate::side::browser::agent::Guard) {
        if !matches!(self.source(), Source::Local { .. }) {
            return;
        }
        match self {
            Runs::Here(runner) => runner.interrupt_guarded(thread_id, valid),
            // The only Local relay is the per-instance deferred fixture. Production remote sources are refused above.
            Runs::There(relay) => {
                if valid() {
                    relay.on_thread("wb_interrupt", thread_id);
                }
            }
        }
    }

    pub fn stop(&self, thread_id: String) {
        match self {
            Runs::Here(runner) => runner.stop(thread_id),
            Runs::There(relay) => relay.on_thread("wb_stop", thread_id),
        }
    }

    pub fn approve(
        &self,
        thread_id: String,
        request_id: String,
        decision: Decision,
        message: Option<String>,
        suggestion: Option<usize>,
        answers: Option<Map<String, Value>>,
    ) {
        match self {
            Runs::Here(runner) => runner.approve(thread_id, request_id, decision, message, suggestion, answers),
            Runs::There(relay) => relay.run(
                "wb_approve",
                json!({
                    "threadId": thread_id, "requestId": request_id, "decision": decision, "message": message,
                    "suggestion": suggestion, "answers": answers,
                }),
                |_| None,
            ),
        }
    }

    /// Approve the plan, then switch the session to `mode`, as on this computer.
    pub fn implement_plan(&self, thread_id: String, request_id: String, mode: PermissionMode, mode_name: &'static str) {
        let relay = match self {
            Runs::Here(runner) => return runner.implement_plan(thread_id, request_id, mode, mode_name),
            Runs::There(relay) => relay,
        };
        let (machines, machine, events) = (relay.machines.clone(), relay.machine.clone(), relay.events.clone());
        crate::code_run::runtime().spawn(async move {
            let lost = |_| "The server's answer was lost.".to_string();
            let approve = json!({ "threadId": thread_id, "requestId": request_id, "decision": Decision::Allow });
            let approved = machines
                .call(&machine, "wb_approve", approve)
                .await
                .map_err(lost)
                .and_then(|a| a);
            let event = match approved {
                Err(error) => CodeEvent::Failed(crate::machine_view::plain_error(&error)),
                Ok(_) => {
                    let mode = json!({ "threadId": thread_id, "permissionMode": mode.as_str() });
                    match machines
                        .call(&machine, "wb_thread_update", mode)
                        .await
                        .map_err(lost)
                        .and_then(|a| a)
                    {
                        Ok(_) => CodeEvent::Changed,
                        Err(_) => CodeEvent::Failed(crate::code_run::plan_mode_error(mode_name)),
                    }
                }
            };
            let _ = events.unbounded_send(event);
        });
    }

    /// A voice call in the session ended: its end-of-call card goes in the session's log, here or on its server.
    pub fn voice_call(&self, thread_id: String, call: nexus_workbench::event::VoiceCall) {
        match self {
            Runs::Here(runner) => runner.voice_call(thread_id, call),
            Runs::There(relay) => relay.run("wb_voice_call", json!({ "threadId": thread_id, "call": call }), |_| {
                None
            }),
        }
    }

    /// An approved purchase reached its confirmation: its receipt goes in the session's log, here or on its server.
    pub fn receipt(&self, thread_id: String, receipt: nexus_workbench::event::Receipt) {
        match self {
            Runs::Here(runner) => runner.receipt(thread_id, receipt),
            Runs::There(relay) => relay.run(
                "wb_receipt",
                json!({ "threadId": thread_id, "receipt": receipt }),
                |_| None,
            ),
        }
    }

    pub fn queue_cancel(&self, thread_id: String, seq: i64) {
        match self {
            Runs::Here(runner) => runner.queue_cancel(thread_id, seq),
            Runs::There(relay) => relay.run("wb_queue_cancel", json!({ "threadId": thread_id, "seq": seq }), |_| {
                None
            }),
        }
    }

    pub fn queue_edit(&self, thread_id: String, seq: i64, text: String) {
        match self {
            Runs::Here(runner) => runner.queue_edit(thread_id, seq, text),
            Runs::There(relay) => relay.run(
                "wb_queue_edit",
                json!({ "threadId": thread_id, "seq": seq, "text": text }),
                |_| None,
            ),
        }
    }

    pub fn queue_move(&self, thread_id: String, seq: i64, before: Option<i64>) {
        match self {
            Runs::Here(runner) => runner.queue_move(thread_id, seq, before),
            Runs::There(relay) => relay.run(
                "wb_queue_move",
                json!({ "threadId": thread_id, "seq": seq, "before": before }),
                |_| None,
            ),
        }
    }

    pub fn queue_hold(&self, thread_id: String, seq: i64, on: bool) {
        match self {
            Runs::Here(runner) => runner.queue_hold(thread_id, seq, on),
            Runs::There(relay) => relay.run(
                "wb_queue_hold",
                json!({ "threadId": thread_id, "seq": seq, "on": on }),
                |_| None,
            ),
        }
    }

    pub fn queue_steer(&self, thread_id: String, seq: i64) {
        match self {
            Runs::Here(runner) => runner.queue_steer(thread_id, seq),
            Runs::There(relay) => relay.run("wb_queue_steer", json!({ "threadId": thread_id, "seq": seq }), |_| None),
        }
    }

    /// A missing field keeps its value. `Some(None)` restores the default model or effort.
    pub fn update(
        &self,
        thread_id: String,
        model: Option<Option<String>>,
        effort: Option<Option<Effort>>,
        mode: Option<PermissionMode>,
    ) -> oneshot::Receiver<Result<Value, String>> {
        self.call(
            "wb_thread_update",
            json!(UpdateArgs {
                thread_id,
                model: model.map(Option::unwrap_or_default),
                effort: effort.map(|effort| effort.map(|effort| effort.as_str().to_string()).unwrap_or_default()),
                permission_mode: mode.map(|mode| mode.as_str().to_string()),
                ..UpdateArgs::default()
            }),
        )
    }

    pub fn update_session(&self, args: UpdateArgs) {
        match self {
            Runs::Here(runner) => runner.update_session(args),
            Runs::There(relay) => relay.run("wb_thread_update", json!(args), |_| None),
        }
    }

    pub fn remove_worktree(&self, thread_id: String) {
        match self {
            Runs::Here(runner) => runner.remove_worktree(thread_id),
            Runs::There(relay) => relay.on_thread("wb_worktree_remove", thread_id),
        }
    }

    /// A new session that goes on from turn `turn` (the latest when None): its id.
    pub fn fork(
        &self,
        thread_id: String,
        turn: Option<i64>,
        subscription: Option<nexus_workbench::ForkSubscription>,
    ) -> BoxFuture<'static, Result<String, String>> {
        let relay = match self {
            Runs::Here(runner) => {
                let forked = runner.fork(thread_id, turn, subscription);
                return async move { forked.await.unwrap_or_else(|_| Err("The fork was cancelled.".into())) }.boxed();
            }
            Runs::There(relay) => relay,
        };
        let forked = relay.request(
            "wb_thread_fork",
            json!({ "threadId": thread_id, "turn": turn, "subscription": subscription }),
        );
        settle_here(forked, |answer| match answer {
            Settled::Answered(Ok(value)) => serde_json::from_value::<ThreadSummary>(value)
                .map(|thread| thread.id)
                .map_err(|error| error.to_string()),
            Settled::Answered(Err(error)) => Err(crate::machine_view::plain_error(&error)),
            Settled::Lost | Settled::TimedOut => Err("The server's answer was lost.".into()),
        })
    }

    /// Read the complete log, including events outside the transcript's visible window.
    pub fn session_events(
        &self,
        thread_id: String,
    ) -> BoxFuture<'static, Result<Vec<nexus_workbench::event::StoredEvent>, String>> {
        let relay = match self {
            Runs::Here(runner) => {
                let read = runner.session_events(thread_id);
                return async move { read.await.unwrap_or_else(|_| Err("The read was cancelled.".into())) }.boxed();
            }
            Runs::There(relay) => relay,
        };
        let request = relay.request("wb_thread_events", json!({ "threadId": thread_id, "afterSeq": 0 }));
        settle_here(request, |answer| match answer {
            Settled::Answered(Ok(value)) => serde_json::from_value(value).map_err(|error| error.to_string()),
            Settled::Answered(Err(error)) => Err(crate::machine_view::plain_error(&error)),
            Settled::Lost | Settled::TimedOut => Err("The server's answer was lost.".into()),
        })
    }

    pub fn update_project(&self, project_id: String, pinned: Option<bool>, archived: Option<bool>) {
        match self {
            Runs::Here(runner) => runner.update_project(project_id, pinned, archived),
            Runs::There(relay) => relay.run(
                "wb_project_update",
                json!({ "projectId": project_id, "pinned": pinned, "archived": archived }),
                |_| None,
            ),
        }
    }

    pub fn rename_project(&self, project_id: String, name: String) {
        match self {
            Runs::Here(runner) => runner.rename_project(project_id, name),
            Runs::There(relay) => relay.run(
                "wb_project_rename",
                json!({ "projectId": project_id, "name": name }),
                |_| None,
            ),
        }
    }

    /// Make a session and send its first message. On a server, a new worktree's branch takes this computer's branch
    /// prefix, which a host does not keep.
    pub fn create(&self, draft: String, mut new: NewSession) {
        let relay = match self {
            Runs::Here(runner) => return runner.create(draft, new),
            Runs::There(relay) => relay,
        };
        if new.provider.is_some() {
            let _ = relay.events.unbounded_send(CodeEvent::StartFailed {
                draft,
                error: "Choose a project on this computer to use a local provider.".into(),
            });
            return;
        }
        let (machines, machine, events) = (relay.machines.clone(), relay.machine.clone(), relay.events.clone());
        let prefix = crate::desktop_settings::load().branch_prefix;
        crate::code_run::runtime().spawn(async move {
            let created = async {
                if new.worktree && new.review.is_none() && new.base.is_none() {
                    let value = machines
                        .call(&machine, "wb_worktree_bases", json!({ "projectId": new.project_id }))
                        .await
                        .map_err(|_| "The server's answer was lost.".to_string())??;
                    let bases: Vec<String> = serde_json::from_value(value).map_err(|error| error.to_string())?;
                    new.base = crate::code_run::default_worktree_base(&bases).cloned();
                }
                // Larger files go up for the session this request makes.
                let request = uuid::Uuid::new_v4().to_string();
                let thread = nexus_workbench::creation_thread_id(&request)?;
                let files = machines.upload(&machine, &thread, &new.attachments).await?;
                let args = CreateArgs {
                    request_id: (!files.is_empty()).then_some(request),
                    project_id: new.project_id,
                    agent: new.agent.as_str().to_string(),
                    model: new.model,
                    permission_mode: new.permission_mode,
                    effort: new.effort.map(|effort| effort.as_str().to_string()),
                    via: new.via.as_str().to_string(),
                    provider: None,
                    images: crate::attachments::session_images(&new.attachments),
                    text: new.text,
                    worktree: new.worktree.then(|| WorktreeArgs {
                        review: new.review,
                        base: new.base,
                        branch_prefix: prefix,
                        ..WorktreeArgs::default()
                    }),
                    orchestration: None,
                    name: None,
                    files,
                };
                let call = if args.files.is_empty() {
                    "wb_thread_create"
                } else {
                    "wb_thread_create_files"
                };
                let value = machines
                    .call(&machine, call, json!(args))
                    .await
                    .map_err(|_| "The server's answer was lost.".to_string())??;
                serde_json::from_value::<ThreadSummary>(value).map_err(|error| error.to_string())
            };
            let event = match created.await {
                Ok(thread) => CodeEvent::Created { draft, id: thread.id },
                Err(error) => CodeEvent::StartFailed {
                    draft,
                    error: crate::machine_view::plain_error(&error),
                },
            };
            let _ = events.unbounded_send(event);
        });
    }
}

/// Opening the Code store, and running its sessions in this window when the Nexus app does not.
impl Workspace {
    /// Open the Code sessions store for this Gateway and `org`, as the Nexus app scopes them (`<gateway>|<org>`).
    /// This build runs the sessions when the Nexus app does not (`code_run.rs`); else it only reads them.
    pub(super) fn open_code_store(&mut self, org: &str, window: &mut Window, cx: &mut Context<Self>) {
        let scope = format!("{}|{}", self.gateway.url(), org);
        self.open_code_scope(scope.into(), window, cx);
    }

    pub(super) fn open_code_scope(
        &mut self,
        scope: nexus_workbench::session_scope::SessionScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.code_scope.as_deref() != Some(scope.as_str()) {
            self.side.clear_side_chats(cx);
            // Another scope's lists wait for their first read (`sidebar_loading`); the same scope opened again keeps
            // its rows on screen while they are read again.
            self.code_list.loaded = false;
        }
        if let View::Code(view) = &mut self.view {
            view.reading = None;
            view.read_again = false;
        }
        self.code_list.cancel();
        self.code_scope = Some(scope.as_str().to_owned());
        self.code_state.gateway_tree.for_scope(scope.as_str());
        inbox_marks::ensure(self.session_notice_scope(cx).as_deref(), cx);
        self.load_diff_comments(cx);
        match &self.runner {
            Some(runner) => runner.set_scope(scope.as_str()),
            None => self.try_run_code(window, cx),
        }
        if self.runner.is_none()
            && let Some(data) = crate::paths::data_dir()
        {
            cx.background_spawn(async move { crate::local_store::migrate(&data) })
                .detach();
        }
        match CodeStore::open(scope) {
            Ok(mut store) => {
                if self.byo_entry()
                    && matches!(self.auth, Auth::SignedIn)
                    && let Some(store) = &mut store
                {
                    store.include_local();
                }
                self.code = store;
                self.code_list.error = None;
            }
            Err(error) => {
                self.code = None;
                self.code_list.error = Some(format!("Could not read Code sessions: {error}").into());
            }
        }
        self.refresh_code(cx);
    }

    /// Try the store's lock once, and run the Code sessions here when it is taken.
    pub(super) fn try_run_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.code_scope.clone() else {
            return;
        };
        // Isolated view tests supply their snapshots; never run a native file watcher on their scheduler.
        #[cfg(test)]
        if self.byo_entry() && self.local_mode.isolated {
            return;
        }
        // The runner another window, or a closed one, holds (`windows.rs`), else the store's lock.
        let (result, started) =
            match crate::windows::runner(cx, self.gateway.url(), &scope, self.gateway.runner_sign_in()) {
                Ok(runner) => (Ok(()), Some(runner)),
                Err(refused) => (Err(refused), None),
            };
        self.owner = self.owner.tried(result, std::time::Instant::now());
        let Some(runner) = started else {
            // Read only: the agents' models still come from this computer, so the chips name them.
            if self.code_agents.is_empty() {
                let agents = crate::code_run::read_agents();
                cx.spawn(async move |this, cx| {
                    if let Ok(agents) = agents.await {
                        let _ = this.update(cx, |this, cx| {
                            if this.code_agents.is_empty() {
                                this.code_agents = agents;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            return;
        };
        self.runner = Some(runner);
        self._take_over = None;
        // This computer's sessions can be asked who controlled them now (`controlled_from.rs`), and a tool request
        // waiting on the card takes the keys (`approval_keys.rs`).
        self.probe_controlled_from(cx);
        self.dock_request_changed(cx);
        // Cloud machines and organization notifications only run for an account.
        if let Some(account) = self.account_gateway() {
            account.update_workspace_services(true);
        }
        read_only::took_over(window, cx);
    }

    /// Another window started the runner (`windows.rs`): this one runs the sessions too, no longer read-only.
    pub(crate) fn adopt_runner(&mut self, runner: Rc<CodeRunner>, window: &mut Window, cx: &mut Context<Self>) {
        if self.runner.is_some() {
            return;
        }
        if let Some(scope) = &self.code_scope {
            runner.set_scope(scope);
        }
        self.owner = self.owner.tried(Ok(()), std::time::Instant::now());
        self.runner = Some(runner);
        self._take_over = None;
        // This computer's sessions can be asked who controlled them now (`controlled_from.rs`), and a tool request
        // waiting on the card takes the keys (`approval_keys.rs`).
        self.probe_controlled_from(cx);
        self.dock_request_changed(cx);
        if let Some(account) = self.account_gateway() {
            account.update_workspace_services(true);
        }
        read_only::took_over(window, cx);
        if let Some(scope) = self.code_scope.clone() {
            self.open_code_scope(scope.into(), window, cx);
        }
        cx.notify();
    }

    /// Whether this window waits for `event`, a reply to what it asked (`windows::Reach::Waiting`): a session it is
    /// starting, or a clone it runs.
    pub(crate) fn waits_for(&self, event: &CodeEvent, cx: &App) -> bool {
        match event {
            // The window that started it, by its draft view: not every window that waits on a start.
            CodeEvent::Created { draft, .. } | CodeEvent::StartFailed { draft, .. } => {
                self.code_form.starting.as_ref() == Some(draft)
                    || self.local_mode.starts.contains_key(draft)
                    || matches!(&self.view, View::Code(view) if view.is_draft() && view.id == *draft)
            }
            CodeEvent::Cloned(_) => self.cloning(cx),
            CodeEvent::AppAction(notice) => matches!(&self.view, View::Code(view) if view.id == notice.thread_id),
            _ => false,
        }
    }

    /// "Take over": the person quits the Nexus app, and this build tries the lock until it is free or the wait ends.
    /// The Nexus app is never stopped from here (`owner.rs`).
    pub(super) fn take_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.owner = self.owner.take_over(std::time::Instant::now());
        if !self.owner.polling() {
            return;
        }
        self._take_over = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(crate::owner::POLL).await;
                let polling = this.update_in(cx, |this, window, cx| {
                    this.try_run_code(window, cx);
                    if this.runner.is_some()
                        && let Some(scope) = this.code_scope.clone()
                    {
                        // The store may not have existed while the Nexus app never wrote it: open it now.
                        this.open_code_scope(scope.into(), window, cx);
                        if let Some(runner) = &this.runner {
                            runner.load_access();
                        }
                    }
                    cx.notify();
                    this.owner.polling()
                });
                if !matches!(polling, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }
}

/// What this window's Code sessions report: streamed text, the store read again, a new session or a problem.
impl Workspace {
    /// The open session's answer streamed further (`stream.rs`): draw it, keeping the end in view when it was.
    pub(super) fn sync_stream(&mut self, cx: &mut Context<Self>) {
        if let Some(chat) = self.open_side_chat() {
            chat.update(cx, |chat, cx| chat.sync_stream(cx));
        }
        if self.stream_changed(cx) {
            self.notify_code_view(cx);
        }
    }

    pub(super) fn stream_changed(&mut self, cx: &mut Context<Self>) -> bool {
        let View::Code(view) = &mut self.view else {
            return false;
        };
        // The transcript's list follows its own end (`FollowMode::Tail`) when the tail item is measured again.
        let text = crate::stream::text(&view.id);
        // What the running sub-agents are still writing, drawn at the end of their open rows.
        let running: Vec<String> = view
            .agents
            .iter()
            .filter(|(_, at)| at.running)
            .map(|(call, _)| call.clone())
            .collect();
        let drafts = crate::stream::agent_texts(&view.id, running.iter().map(String::as_str));
        let agents = view.stream_agents(drafts);
        // A spoken turn hears the answer as the agent writes it (`session_voice.rs`).
        self.code_state
            .voice
            .follow(&view.id, &view.blocks, text.as_deref(), cx);
        view.stream(text, cx) | agents
    }

    /// Read the projects again, this computer's then each server's, and the open Code session when it moved.
    pub(super) fn refresh_code(&mut self, cx: &mut Context<Self>) {
        let _span = crate::watchdog::span("Workspace::refresh_code");
        self.update_code_blocker();
        self.refresh_code_overview(cx);
        self.read_code_transcript(cx);
        if self.stream_changed(cx) {
            cx.notify();
        }
        self.sync_working();
    }

    /// What this build's Code sessions report: read the store again, open a new session, or show a problem.
    pub(crate) fn on_code_events(&mut self, events: Vec<CodeEvent>, window: &mut Window, cx: &mut Context<Self>) {
        let _span = crate::watchdog::span("Workspace::on_code_events");
        // Streamed text alone: the open view draws it, and nothing is read again (`stream.rs`).
        if events.iter().all(|event| matches!(event, CodeEvent::Streamed)) {
            self.sync_stream(cx);
            return;
        }
        for event in events {
            match event {
                CodeEvent::Changed | CodeEvent::Streamed => {}
                CodeEvent::TurnEnded(id) => self.update_followed_share(&id, cx),
                CodeEvent::AppAction(notice) => self.show_app_action(notice, cx),
                // The draft view takes the session's id in place; with it closed, the session only joins the list.
                CodeEvent::Created { draft, id } => {
                    if self.local_mode.starts.remove(&draft).is_some() {
                        self.record_first_local_turn();
                    }
                    self.release_pending_first_provider(&draft, cx);
                    if self.code_form.starting.as_ref() == Some(&draft) {
                        self.code_form.starting = None;
                        if let Some(start) = self.cloud_ui.starting.take() {
                            self.place_project_start(&start);
                        }
                        self.clear_first_provider(cx);
                        // Started from a sidebar project with no repository: the session is filed there.
                        self.file_new_chat(&id);
                    }
                    // Started from a section's "+": it goes in that section, even with New session opened again since.
                    self.file_section_start(&draft, &id);
                    if self.pending_created(&draft, &id, cx) {
                        self.rename_draft(&draft, &id, cx);
                    }
                    self.refresh_code(cx);
                }
                // A project added from the sidebar or the project menu opens a new session in it.
                CodeEvent::ProjectAdded {
                    id, scope, generation, ..
                } => {
                    if self.project_scope_ready(cx)
                        && self.code_scope.as_deref() == Some(scope.as_str())
                        && self
                            .runner
                            .as_ref()
                            .is_some_and(|runner| runner.owns_project_result(&scope, generation))
                    {
                        // Its head joins the list wherever its order puts it: the list scrolls to it.
                        self.sidebar.edit(cx, |sidebar, cx| sidebar.reveal(&id, cx));
                        self.open_new_code_in(id, window, cx);
                    } else {
                        self.project_add_refused("The project was added, but the active workspace changed.", cx);
                    }
                }
                CodeEvent::ProjectAddFailed { error, .. } => self.show_project_add_failure(&error, cx),
                CodeEvent::Cloned(cloned) => self.cloned(cloned, window, cx),
                CodeEvent::Agents(agents) => {
                    self.code_agents = agents;
                    self.refresh_auto_route(cx);
                }
                // Read with the sign-in it names: another organization's answer, landing after a switch, is dropped.
                CodeEvent::Access { credential, access } => {
                    if credential.is_some() && credential == self.gateway.marker() {
                        self.code_form.access = Some(access);
                        self.refresh_auto_route(cx);
                        self.plans_access_read(window, cx);
                        // A key that landed sends the message held for it.
                        self.key_check(window, cx);
                    }
                }
                CodeEvent::Unsent {
                    thread_id,
                    text,
                    attachments,
                    error,
                } => {
                    self.code_state.voice.unsent(&thread_id, cx);
                    self.unsent(&thread_id, text, attachments, error, window, cx)
                }
                CodeEvent::StartFailed { draft, error } => {
                    // A spoken first prompt hears that its session did not start (`session_voice.rs`).
                    self.code_state.voice.unsent(&draft, cx);
                    // Another window's start, or one already answered, is not this one's.
                    let ours = self.code_form.starting.as_ref() == Some(&draft);
                    if ours && (self.cloud_ui.starting.is_some() || self.start_upload_unsettled()) {
                        self.fail_start_upload(window, cx);
                    }
                    let start = if ours {
                        self.code_form.starting = None;
                        self.cloud_ui.starting.take()
                    } else {
                        None
                    };
                    let provider_start = self.local_mode.starts.remove(&draft).flatten();
                    self.release_pending_first_provider(&draft, cx);
                    if ours
                        && self.is_local()
                        && matches!(&self.view, View::Code(view) if view.id == draft
                            && view.pending.as_ref().is_some_and(|pending| pending.new.provider.is_some()))
                    {
                        self.edit_pending(window, cx);
                        self.code_form.require_provider_reselection(error);
                        self.load_local_provider_choices(cx);
                        continue;
                    }
                    if let Some(start) = provider_start {
                        self.sync_draft(window, cx);
                        self.restore_submitted_draft(start.submission, None, window, cx);
                        self.local_mode.failed_provider_drafts.insert(start.project, error);
                        continue;
                    }
                    // Gateway refused the start: back to this computer, message kept (`cloud_default.rs`).
                    let refused = start.as_ref().and_then(|start| start.run.take_refused());
                    if ours && let Some(line) = refused {
                        self.project_start_refused(&draft, start, line, window, cx);
                        continue;
                    }
                    if self.pending_failed(&draft, &error) {
                        self.start_waits_for_sign_in(&draft, &error, cx);
                    } else {
                        // Its view is closed (another session is open): its messages are not lost with it.
                        match start {
                            Some(start) => {
                                self.keep_failed_start(&start, window, cx);
                                self.composer.set_note(
                                    Some(format!("{error} Your messages are kept in New session.").into()),
                                    cx,
                                );
                            }
                            None => self.composer.set_note(Some(error.into()), cx),
                        }
                    }
                }
                // Another command's failure (approve, stop, rename, the agents' list): a note. A start goes on.
                CodeEvent::Failed(error) => {
                    // A queued chip's Send now or take back that failed can be pressed again.
                    if let View::Code(view) = &mut self.view {
                        view.dock.acting.clear();
                    }
                    self.composer.edit(cx, |composer, _| composer.note = Some(error.into()));
                }
            }
        }
        self.refresh_code(cx);
        // A request for a secret opened or closed (`secret_card.rs`); a consent prompt shows at the next draw.
        self.follow_secret_request(window, cx);
        self.dock_request_changed(cx);
        cx.notify();
    }
}

/// Stop on a session that runs on a server or a cloud machine: "Stopping…" until its turn ends (`code_stop.rs`).
impl Workspace {
    /// Stop the open Code session's turn. On a server or a cloud machine, the composer says "Stopping…" until the
    /// session's list says the turn ended, or until `STOP_CONFIRM` passes.
    pub(super) fn stop_code_turn(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(runs) = self.runs(&id) else {
            return;
        };
        // This computer's runner stops the turn at once.
        if !matches!(runs, Runs::There(_)) {
            runs.interrupt(id);
            return;
        }
        let pressed = std::time::Instant::now();
        // A stop of this session already on its way: nothing is sent twice.
        if !self.code_state.stops.press(&id, pressed) {
            return;
        }
        let Some(answer) = runs.interrupt_answered(id.clone()) else {
            return;
        };
        let answered = id.clone();
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = answer
                    && this.code_state.stops.mark(&answered).is_some()
                {
                    this.code_state.stops.failed(&answered);
                    if matches!(&this.view, View::Code(view) if view.id == answered) {
                        this.composer.set_note(Some(error.into()), cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        let deadline = cx
            .background_executor()
            .timer(nexus_desktop_core::agent_children::STOP_CONFIRM);
        cx.spawn(async move |this, cx| {
            deadline.await;
            let _ = this.update(cx, |this, cx| {
                this.code_state.stops.expired(&id, pressed);
                this.show_code_stop(cx);
                cx.notify();
            });
        })
        .detach();
        self.show_code_stop(cx);
        cx.notify();
    }

    /// The session list landed: a stopped session's mark goes, and the composer shows the open session's stop.
    pub(super) fn settle_code_stops(&mut self, cx: &mut Context<Self>) {
        let running: std::collections::HashSet<&str> = self
            .projects
            .iter()
            .flat_map(|project| &project.sessions)
            .filter(|session| session.status == crate::code::Status::Running)
            .map(|session| session.id.as_str())
            .collect();
        self.code_state
            .stops
            .read_with(std::time::Instant::now(), |id| running.contains(id));
        self.show_code_stop(cx);
    }

    /// The composer's note for the open session's stop (`code_stop::stop_note`).
    fn show_code_stop(&mut self, cx: &mut Context<Self>) {
        let mark = match &self.view {
            View::Code(view) => self.code_state.stops.mark(&view.id),
            _ => None,
        };
        let current = self.composer.state(cx).note.as_deref();
        if let Some(note) = super::code_stop::stop_note(mark, current) {
            self.composer.set_note(note, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Runs;

    #[test]
    fn an_answer_already_in_comes_back_without_waiting_on_the_runtime() {
        // The fixture's machine is unknown, so the refusal is in at once: the caller has it before it waits.
        let mut read = Runs::isolated().call("wb_overview", serde_json::json!({}));
        assert!(matches!(read.try_recv(), Ok(Some(Err(_)))));
    }
}
