//! Calls that a view names itself ([`CodeRunner::call`]) and that another part of the runner already does over the
//! core protocol: the session menu's switches, the turns on Fork's page, and the session that a page's comments start.

use nexus_workbench::Host as _;
use nexus_workbench::api::{CreateArgs, StartAuthority, UpdateArgs};
use nexus_workbench::event::{Effort, SessionAgent, Via};
use serde::Deserialize;
use serde_json::{Value, json};

use super::engine_start::{For, Start};
use super::related_sessions::started;
use super::{Answer, CodeRunner, NewSession};
use crate::attachments::Draft;

impl CodeRunner {
    /// The older call `name`, by the part that has it. None: no such part, so the caller sends it as it is.
    pub(super) fn named_call(&self, name: &'static str, args: &Value) -> Option<Answer<Value>> {
        match name {
            "wb_thread_update" => Some(self.change_session(UpdateArgs::deserialize(args).ok()?)),
            "wb_thread_create" => Some(self.start_named(new_session(args)?, args.clone())),
            "wb_changed_turns" => {
                let (workspace, args) = (self.workspace(args["threadId"].as_str()?), args.clone());
                Some(self.ask(move |api| async move {
                    match workspace.read(name, json!({})).await {
                        Some(turns) => Ok(turns),
                        None => api.call(name, args).await,
                    }
                }))
            }
            _ => None,
        }
    }

    /// Starts `new` and answers with its session. `older`: the same start, for the older way.
    fn start_named(&self, new: NewSession, mut older: Value) -> Answer<Value> {
        let account = StartAuthority {
            scope: self.host.scope(),
            identity: self.host.session_choice_identity(),
        };
        // No person's input for an MCP server's setup: the page asks, not a message that they typed.
        let (engine, data) = (self.engine_to_start(&None), self.host.data.clone());
        self.ask(move |api| async move {
            if let Some(engine) = engine {
                match engine.start(&new, For::Here(&account)).await? {
                    Start::Session(id) => {
                        return serde_json::to_value(started(&data, &id)?).map_err(|error| error.to_string());
                    }
                    // The same request, so a session that did start is answered, not started again.
                    Start::Older(request) => older["requestId"] = request.into(),
                    Start::OlderThere => {}
                }
            }
            api.call("wb_thread_create", older).await
        })
    }
}

/// `wb_thread_create`'s arguments as a new session. None: they ask for what a new session here cannot say.
fn new_session(args: &Value) -> Option<NewSession> {
    let args = CreateArgs::deserialize(args).ok()?;
    let more = args.request_id.is_some()
        || args.fast.is_some()
        || args.orchestration.is_some()
        || args.name.is_some()
        || args.worktree.is_some()
        || !args.images.is_empty()
        || !args.files.is_empty();
    if more {
        return None;
    }
    let effort = match &args.effort {
        Some(effort) => Some(Effort::parse(effort)?),
        None => None,
    };
    Some(NewSession {
        project_id: args.project_id,
        agent: SessionAgent::parse(&args.agent)?,
        model: args.model,
        permission_mode: args.permission_mode,
        effort,
        via: Via::parse(&args.via)?,
        provider: args.provider,
        worktree: false,
        review: None,
        base: None,
        text: args.text,
        attachments: Draft::default(),
    })
}

#[cfg(test)]
#[path = "named_calls_tests.rs"]
mod tests;
