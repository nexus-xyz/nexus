//! A tool that waits for an app: an open prompt of kind `ui` (docs/protocol, "Requests to an app"). The prompt is an
//! `approval` event with a `feature`, and it is open for as long as its run waits. The first answer wins: it takes the
//! prompt out of the run's open ones. The run's end takes it out too, and drops [`UiAnswers`]' other side.
//!
//! Work that an app does by itself, such as a step in the browser, waits for no person. It opens no prompt, and the
//! session stays at work ([`Workbench::open_app_work`]). It ends with the run too.
//!
//! What an app answers never reaches the log: the prompt closes with `allow` and nothing more.

use serde_json::Value;
use tokio::sync::oneshot;

use crate::event::{Decision, WbEvent};
use crate::{Asked, REQUEST_GONE, Result, Workbench, now_ms};

/// The message of a prompt that closed because no app took it.
pub const UNAVAILABLE: &str = "ui_unavailable";

/// The message of a prompt whose work the app could not do. What the app says goes to the agent only.
pub const FAILED: &str = "ui_failed";

/// The work a tool needs an app for.
#[derive(Debug, Clone)]
pub struct UiAsk {
    pub id: String,
    /// The app feature, such as `secret`.
    pub feature: String,
    pub command: String,
    pub args: Value,
    /// One line for the person.
    pub summary: String,
}

/// How a prompt ended.
#[derive(Debug, Clone, PartialEq)]
pub enum UiAnswer {
    /// The app did the work, and this is its answer.
    Done(Value),
    /// The app could not do it, and says why to the agent.
    Failed(String),
    /// The person said no.
    Denied,
    /// No app took it in time.
    Unavailable,
}

/// Gets the prompt's answer. It fails when the run ended first.
pub type UiAnswers = oneshot::Receiver<UiAnswer>;

impl Workbench {
    /// Opens a prompt of the session's running agent.
    pub fn open_ui_prompt(&self, session: &str, ask: UiAsk) -> Result<UiAnswers> {
        let live = self.live(session).ok_or("The session's agent is not running.")?;
        if self.record(session)?.summary.side_chat {
            return Err(crate::side_chat::ASK_REFUSED.into());
        }
        let (answer, answers) = oneshot::channel();
        let asked = Asked {
            deny_only: false,
            tool: ask.command.clone(),
            input: ask.args.clone(),
            owner: None,
            tool_use_id: None,
            at: now_ms(),
            ui: Some(answer),
            nexus: None,
        };
        {
            let mut state = live.state();
            if state.done {
                return Err("The session's agent is not running.".into());
            }
            state.pending.insert(ask.id.clone(), asked);
        }
        let opened = self.append_from(
            session,
            &live,
            WbEvent::Approval {
                request_id: ask.id.clone(),
                tool_use_id: None,
                tool: ask.command,
                input: ask.args,
                description: Some(ask.summary),
                suggestions: Vec::new(),
                parent: None,
                feature: Some(ask.feature),
            },
        );
        if let Err(error) = opened {
            live.state().pending.remove(&ask.id);
            return Err(error);
        }
        self.refresh_status(session, &live)?;
        Ok(answers)
    }

    /// The session's running agent waits for work `id` that an app does by itself.
    pub fn open_app_work(&self, session: &str, id: &str) -> Result<UiAnswers> {
        const NOT_RUNNING: &str = "The session's agent is not running.";
        let live = self.live(session).ok_or(NOT_RUNNING)?;
        let (answer, answers) = oneshot::channel();
        let mut state = live.state();
        if state.done {
            return Err(NOT_RUNNING.into());
        }
        state.app_work.insert(id.to_owned(), answer);
        Ok(answers)
    }

    /// Gives work `id` its answer. False: it ended before.
    pub fn close_app_work(&self, session: &str, id: &str, answer: UiAnswer) -> bool {
        let waits = self.live(session).and_then(|live| live.state().app_work.remove(id));
        waits.is_some_and(|waits| waits.send(answer).is_ok())
    }

    /// Closes prompt `request`. False: it closed before.
    pub fn close_ui_prompt(&self, session: &str, request: &str, answer: UiAnswer) -> Result<bool> {
        let Some(live) = self.live(session) else {
            return Ok(false);
        };
        let tool = {
            let mut state = live.state();
            if state.pending.get(request).is_none_or(|asked| asked.ui.is_none()) {
                return Ok(false);
            }
            state.pending.remove(request).and_then(|asked| asked.ui)
        };
        let (decision, message) = match &answer {
            UiAnswer::Done(_) => (Decision::Allow, None),
            UiAnswer::Failed(_) => (Decision::Deny, Some(FAILED.to_owned())),
            UiAnswer::Denied => (Decision::Deny, None),
            UiAnswer::Unavailable => (Decision::Deny, Some(UNAVAILABLE.to_owned())),
        };
        let closed = self.append_from(
            session,
            &live,
            WbEvent::ApprovalResolved {
                request_id: request.to_owned(),
                decision,
                message,
            },
        );
        // The tool goes on even if the log could not take the line: the prompt is closed either way.
        if let Some(tool) = tool {
            let _ = tool.send(answer);
        }
        closed?;
        self.refresh_status(session, &live)?;
        Ok(true)
    }

    /// An answer to a permission, given to prompt `request` instead. `None`: it is no `ui` prompt. The person can only
    /// say no here: the work itself is an app's.
    pub(crate) fn answer_as_permission(&self, session: &str, request: &str, decision: Decision) -> Option<Result<()>> {
        let live = self.live(session)?;
        live.state().pending.get(request)?.ui.as_ref()?;
        Some(match decision {
            Decision::Allow | Decision::AllowSession => {
                Err("Answer this in the Nexus app that shows it. Here you can only deny it.".into())
            }
            Decision::Deny | Decision::Expired => self
                .close_ui_prompt(session, request, UiAnswer::Denied)
                .and_then(|closed| closed.then_some(()).ok_or_else(|| REQUEST_GONE.into())),
        })
    }
}
