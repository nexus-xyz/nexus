//! What an agent asks the person for beside its prompts: `answerSessionRequest` and `undoSessionAction`. A scenario
//! makes the agent ask for anything (`emit` with `request`), or run one of two app actions (`emit` with `runs`):
//! `session.archive`, which can be undone, and `session.delete`, which asks first.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::requests::{AnswerSessionRequestArgs, SessionRequestAnswer, UndoSessionActionArgs};
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::{FakeServer, Follows, clock, text};

/// How long an undo stays.
const KEEP_MS: u64 = 30 * 60_000;

/// An archive that can still be undone.
#[derive(Debug, Clone)]
pub(crate) struct Undoable {
    action: Value,
    archived: Vec<String>,
    deadline: u64,
}

/// A request that waits, as the wire has it.
#[derive(Debug, Clone)]
struct Asked {
    request: Value,
    /// The session that a yes deletes.
    deletes: Option<String>,
}

impl Asked {
    fn is_proposal(&self, id: &str) -> bool {
        self.request["id"] == id && self.request["kind"] == "customAgent"
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Asks {
    requests: Vec<Asked>,
    undoable: Vec<Undoable>,
}

impl Asks {
    pub(crate) fn requests(&self) -> Value {
        self.requests.iter().map(|asked| asked.request.clone()).collect()
    }

    pub(crate) fn actions(&self) -> Value {
        self.undoable.iter().map(|kept| kept.action.clone()).collect()
    }

    /// Whether the agent's proposal of a custom agent with this id waits.
    pub(crate) fn proposes(&self, request: &str) -> bool {
        self.requests.iter().any(|asked| asked.is_proposal(request))
    }

    pub(crate) fn proposal_ends(&mut self, request: &str) {
        self.requests.retain(|asked| !asked.is_proposal(request));
    }
}

impl FakeServer {
    /// The agent of `id` asks for `request`, a whole one as the wire has it.
    pub(crate) fn agent_asks(&mut self, id: &str, request: Value, deletes: Option<String>) {
        if let Ok(session) = self.session_mut(id) {
            session.asks.requests.push(Asked { request, deletes });
        }
    }

    /// The agent of `id` runs an app action.
    pub(crate) fn agent_runs(&mut self, id: &str, run: &Value) {
        let (action, now, until) = (text(run, "action"), self.now(), clock::time(self.clock + KEEP_MS));
        let args = &run["args"];
        self.ask_counter += 1;
        if action == "session.delete" {
            let target = text(args, "session_id");
            let title = self.session(&target).map(|session| session.row["title"].clone());
            let question = format!("Delete “{}”?", title.unwrap_or_default().as_str().unwrap_or_default());
            let asked = json!({
                "action": action, "question": question, "detail": "Its transcript goes for good.",
            });
            let request = json!({"id": format!("r_{}", self.ask_counter), "kind": "runAction", "action": asked});
            return self.agent_asks(id, request, Some(target));
        }
        let ids = args["session_ids"].as_array().into_iter().flatten();
        let archived: Vec<String> = ids.filter_map(Value::as_str).map(str::to_owned).collect();
        self.archive(&archived, true);
        let (count, names) = (archived.len(), archived.join(", "));
        let what = format!("archived {count} session{}", if count == 1 { "" } else { "s" });
        let kept = Undoable {
            action: json!({
                "run": format!("u_{}", self.ask_counter), "action": action, "text": what, "at": now, "until": until,
            }),
            archived,
            deadline: self.clock + KEEP_MS,
        };
        let notice = json!({"kind": "notice", "text": format!("App action {action}: {what} ({names}).")});
        let _ = self.store(id, notice, None);
        if let Ok(session) = self.session_mut(id) {
            session.asks.undoable.push(kept);
        }
    }

    fn archive(&mut self, ids: &[String], archived: bool) {
        for id in ids {
            if let Ok(session) = self.session_mut(id) {
                session.row.insert("archived".into(), archived.into());
            }
        }
    }

    /// An approved delete deletes. A new session does not start: a scenario makes one itself.
    pub(crate) fn answer_asked(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: AnswerSessionRequestArgs = parse(args)?;
        let session = self.session_mut(&args.session)?;
        let takes = match args.answer {
            SessionRequestAnswer::Approve | SessionRequestAnswer::Decline => "runAction",
            _ => "startSession",
        };
        let waits = |asked: &Asked| asked.request["id"] == args.request && asked.request["kind"] == takes;
        let Some(at) = session.asks.requests.iter().position(waits) else {
            let message = format!("Request {} is not open.", args.request);
            return Err(ErrorObject::new("prompt_not_open", message).with_param("request"));
        };
        let asked = session.asks.requests.remove(at);
        if args.answer == SessionRequestAnswer::Approve
            && let Some(session) = asked.deletes
        {
            after.push(Effect::Delete { session });
        }
        Ok(json!({}))
    }

    pub(crate) fn undo_action(&mut self, args: &Value) -> Answer {
        let args: UndoSessionActionArgs = parse(args)?;
        let clock = self.clock;
        let undoable = &mut self.session_mut(&args.session)?.asks.undoable;
        undoable.retain(|kept| kept.deadline > clock);
        let Some(at) = undoable.iter().position(|kept| kept.action["run"] == args.run) else {
            let message = "This change can't be undone any more.";
            return Err(ErrorObject::new("invalid_request", message));
        };
        let kept = undoable.remove(at);
        self.archive(&kept.archived, false);
        Ok(json!({}))
    }

    /// Sends each watch on a session what its agent asks for, when it changed since the watch last said it.
    pub(crate) fn send_asks(&mut self) {
        let mut changed = Vec::new();
        for (sub, watch) in &mut self.watches {
            if let Follows::Events { asks: said, .. } = &mut watch.follows
                && let Some(session) = self.sessions.get(&watch.session)
            {
                let now = (session.asks.requests(), session.asks.actions());
                if *said != now {
                    *said = now.clone();
                    let payload = json!({"session": watch.session, "requests": now.0, "actions": now.1});
                    changed.push((*sub, payload));
                }
            }
        }
        for (sub, payload) in changed {
            self.send_to(sub, "sessionRequests", payload, None);
        }
    }
}
