use std::collections::{HashMap, VecDeque};

use serde_json::{Value, json};
use uuid::Uuid;

use super::wire::{self, Id, Message, RpcError};
use super::{hooks_refusal, initialize, session};
use crate::driver::{InputOrigin, Out, Protocol, QueuedTurn, Say, Start, check_mode};
use crate::event::{PermissionMode, SessionAgent, WbEvent};
use crate::harness::muse::permission_profile;

mod cards;
mod items;
mod turns;

use turns::{Prompt, RunningTurn, SentSteer, Steer, Submitted};

pub(crate) struct Driver {
    cwd: String,
    resume: Option<String>,
    unsupported_history: bool,
    model: Option<String>,
    mode: PermissionMode,
    session: Option<String>,
    closed: bool,
    setup: session::Setup,
    opening: Option<Opening>,
    next_id: i64,
    pending: HashMap<i64, Request>,
    turn: Option<RunningTurn>,
    submitted: Option<Submitted>,
    steers: HashMap<String, SentSteer>,
    modes: VecDeque<(String, &'static str)>,
    queue: VecDeque<Prompt>,
    receipts: HashMap<String, InputOrigin>,
    items: items::Items,
    interrupts: HashMap<String, turns::Interrupt>,
    cards: cards::Cards,
}

struct Opening {
    id: String,
    version: String,
    model: Option<String>,
}

enum Request {
    Initialize,
    Catalog(String),
    ResumePath(String),
    Hooks,
    Inventory(Option<String>),
    Session(String, &'static str),
    Start(String),
    Mode { request: String, profile: &'static str },
    Card(cards::CardReply),
    Interrupt(String),
    Unqueue(String),
    Steer { turn: String, command: String },
}

impl Driver {
    pub(crate) fn new(start: &Start) -> Self {
        Self {
            cwd: start.cwd.into(),
            resume: start.resume.then(|| start.native_id.into()),
            unsupported_history: start.fork || start.rewind.is_some() || start.rewind_required,
            model: start.model.map(str::to_owned),
            mode: start.mode,
            session: None,
            closed: false,
            setup: session::Setup::default(),
            opening: None,
            next_id: 0,
            pending: HashMap::new(),
            turn: None,
            submitted: None,
            steers: HashMap::new(),
            modes: VecDeque::new(),
            queue: VecDeque::new(),
            receipts: HashMap::new(),
            items: items::Items::default(),
            interrupts: HashMap::new(),
            cards: cards::Cards::default(),
        }
    }

    fn request(&mut self, kind: Request, method: &str, params: Value) -> Out {
        self.next_id += 1;
        self.pending.insert(self.next_id, kind);
        send(wire::request(&Id::Number(self.next_id), method, Some(params)))
    }

    fn command(&mut self, kind: Request, method: &str, params: Value) -> Out {
        self.request(kind, method, wire::command_params(params, &command_id()))
    }

    fn open_session(&mut self, info: &Value) -> Result<Vec<Out>, String> {
        let version = initialize::check(info)?.to_owned();
        self.setup.begin()?;
        Ok(vec![
            send(wire::notification("initialized", None)),
            self.request(Request::Catalog(version), "mcpServer/list", json!({})),
        ])
    }

    fn catalog(&mut self, version: String, result: &Value) -> Result<Vec<Out>, String> {
        self.setup.check_catalog(result)?;
        if let Some(id) = &self.resume {
            let params = json!({"sessionId": id, "excludeItems": true});
            return Ok(vec![self.request(Request::ResumePath(version), "session/read", params)]);
        }
        self.send_open(version)
    }

    fn send_open(&mut self, version: String) -> Result<Vec<Out>, String> {
        let profile = permission_profile(self.mode).ok_or("Muse Code could not select a permission profile.")?;
        let mut params = json!({"permissionProfile": profile, "config": self.setup.config()});
        if let Some(model) = &self.model {
            params["modelId"] = json!(model);
        }
        let method = if let Some(id) = &self.resume {
            params["sessionId"] = json!(id);
            params["excludeItems"] = json!(true);
            params["autoRecover"] = json!(false);
            "session/resume"
        } else {
            params["workspaceRoot"] = json!(self.cwd);
            "session/start"
        };
        Ok(vec![self.command(Request::Session(version, profile), method, params)])
    }

    fn opened(&mut self, version: String, profile: &str, result: &Value) -> Result<Vec<Out>, String> {
        let session = &result["session"];
        check_profile(&session["permissionState"], profile)?;
        let id = string(session, "sessionId").ok_or("Muse Code did not report a session ID.")?;
        if self.resume.as_deref().is_some_and(|resume| resume != id) {
            return Err("Muse Code returned a different session. Check which session you are resuming.".into());
        }
        let model = string(session, "modelId");
        if self.model.as_deref().is_some_and(|requested| Some(requested) != model) {
            return Err("Muse Code did not select the requested model. Choose a model that Muse Code offers.".into());
        }
        if !session["activeTurnId"].is_null() {
            return Err("Muse Code has a running turn. Stop it in Muse Code and try again.".into());
        }
        self.setup.check_admission(result)?;
        self.opening = Some(Opening {
            id: id.into(),
            version,
            model: model.map(str::to_owned),
        });
        if self.setup.trusted {
            Ok(vec![self.check_inventory()])
        } else {
            Ok(vec![self.request(
                Request::Hooks,
                "hook/list",
                json!({"sessionId": id}),
            )])
        }
    }

    fn checked_hooks(&mut self, result: &Value) -> Result<Vec<Out>, String> {
        let hooks = result["hooks"].as_array().ok_or_else(|| hooks_refusal(None))?;
        if hooks
            .iter()
            .any(|hook| hook["handlerKind"] == "project" && hook["enabled"].as_bool() != Some(false))
        {
            return Err(hooks_refusal(None));
        }
        Ok(vec![self.check_inventory()])
    }

    fn check_inventory(&mut self) -> Out {
        let opening = self.opening.as_ref().expect("inventory check follows session open");
        let params = json!({"sessionId": opening.id, "includeTools": true});
        self.request(Request::Inventory(None), session::INVENTORY, params)
    }

    fn checked_inventory(&mut self, result: &Value) -> Result<Vec<Out>, String> {
        let health = self.setup.inventory(result)?;
        let mut out = vec![Out::Observe(json!({"mcp": health}))];
        match self.setup.ready(result) {
            Ok(true) => {
                let Opening { id, version, model } = self.opening.take().expect("startup inventory");
                self.session = Some(id.clone());
                out.push(Out::Init {
                    native_id: id,
                    model,
                    version: Some(version),
                });
                out.extend(self.next_turn());
            }
            Ok(false) => {}
            Err(error) => out.extend(self.close(error)),
        }
        Ok(out)
    }

    fn response(&mut self, id: i64, result: Result<Value, RpcError>) -> Vec<Out> {
        let Some(request) = self.pending.remove(&id) else {
            return vec![];
        };
        if let Err(error) = self.setup.check_deadline() {
            return self.close(error);
        }
        let result = match (request, result) {
            (Request::Initialize, Ok(info)) => self.open_session(&info),
            (Request::Initialize, Err(_)) => Err("Muse Code could not initialize. Check its installation.".into()),
            (Request::Catalog(version), Ok(result)) => self.catalog(version, &result),
            (Request::Catalog(_), Err(_)) | (Request::Inventory(None), Err(_)) => {
                Err(session::TOOLS_UNAVAILABLE.into())
            }
            (Request::ResumePath(version), Ok(result)) if result["session"]["workspaceRoot"] == self.cwd => {
                self.send_open(version)
            }
            (Request::ResumePath(_), _) => Err(
                "Muse Code could not verify the saved session folder. Open the original folder or start a new session."
                    .into(),
            ),
            (Request::Session(version, profile), Ok(result)) => self.opened(version, profile, &result),
            (Request::Session(..), Err(error)) => {
                Err(session::open_failure(&error, self.resume.is_some(), self.setup.trusted))
            }
            (Request::Hooks, Ok(result)) => self.checked_hooks(&result),
            (Request::Hooks, Err(_)) => Err(hooks_refusal(None)),
            (Request::Inventory(None), Ok(result)) => self.checked_inventory(&result),
            (Request::Inventory(Some(request_id)), result) => Ok(vec![Out::Answered {
                request_id,
                result: result
                    .map_err(|_| session::TOOLS_UNAVAILABLE.to_string())
                    .and_then(|result| self.setup.inventory(&result))
                    .map(|servers| json!({"servers": servers})),
            }]),
            (Request::Start(turn), result) => self.start_result(&turn, result),
            (Request::Mode { request, profile }, result) => {
                let checked = result.map_err(|error| error.message).and_then(|result| {
                    if string(&result, "status") != Some("accepted")
                        || !matches!(string(&result, "applyOutcome"), Some("completed" | "noop"))
                    {
                        return Err("Muse Code returned an unknown mode change result. Restart the session.".into());
                    }
                    check_profile(&result["permissionState"], profile)
                });
                match checked {
                    Ok(()) => {
                        let mut out = vec![ack(request, None)];
                        out.extend(self.next_turn());
                        Ok(out)
                    }
                    Err(error) => {
                        let mut out = vec![ack(request, Some(error.clone()))];
                        out.extend(self.close(error));
                        Ok(out)
                    }
                }
            }
            (Request::Card(reply), result) => Ok(self.card_result(reply, result)),
            (Request::Interrupt(turn), result) => Ok(self.interrupt_result(&turn, result)),
            (Request::Unqueue(_), Ok(_)) => Ok(vec![]),
            (Request::Unqueue(turn), Err(_)) => Ok(self.unqueue_failed(&turn)),
            (Request::Steer { turn, command }, result) => Ok(self.steer_result(&turn, &command, result)),
        };
        result.unwrap_or_else(|error| self.close(error))
    }

    fn notify(&mut self, method: &str, params: &Value) -> Vec<Out> {
        if self.session.is_none() || string(params, "sessionId") != self.session.as_deref() {
            return vec![];
        }
        let item = &params["item"];
        let owns_turn = |value: &Value| {
            self.turn
                .as_ref()
                .is_some_and(|turn| string(value, "turnId") == Some(&turn.id))
        };
        match method {
            "mcpServer/forfeited" => string(params, "server").map_or_else(Vec::new, |name| {
                vec![Out::Observe(
                    json!({"mcpUpdate": {"name": name, "status": "disconnected"}}),
                )]
            }),
            "turn/started" => self.started(params),
            "turn/unqueued" => string(params, "turnId").map_or_else(Vec::new, |id| self.unqueued(id)),
            "turn/completed" if owns_turn(params) => {
                let terminal = string(params, "terminal");
                let error = match terminal {
                    Some("completed" | "cancelled") => None,
                    Some("failed") => Some(
                        string(&params["error"], "message")
                            .or_else(|| string(params, "reason"))
                            .unwrap_or("Muse Code could not finish the turn.")
                            .into(),
                    ),
                    _ => Some("Muse Code reported an unknown turn result.".into()),
                };
                self.end_turn(
                    error,
                    terminal == Some("cancelled"),
                    params["durationMs"].as_u64().unwrap_or(0),
                )
            }
            "item/started" | "item/updated" | "item/completed" if owns_turn(item) => {
                if method == "item/completed" && string(item, "kind") == Some("userMessage") {
                    return string(item, "commandId").map_or_else(Vec::new, |id| self.record_input(id));
                }
                self.items.item(method, item)
            }
            "item/delta" => self.items.delta(params),
            _ => self.cards.notified(method, params),
        }
    }

    fn close(&mut self, error: String) -> Vec<Out> {
        self.closed = true;
        let mut out: Vec<_> = self
            .modes
            .drain(..)
            .map(|(request, _)| ack(request, Some(error.clone())))
            .collect();
        out.extend(self.cards.close());
        out.extend([
            Out::Event(WbEvent::Error {
                text: error,
                detail: None,
            }),
            Out::Close,
        ]);
        out
    }
}

impl Protocol for Driver {
    fn open(&mut self) -> Vec<Out> {
        if let Err(error) = check_mode(SessionAgent::Muse, self.mode, None) {
            return self.close(format!("{error} Choose Plan or another offered mode."));
        }
        if self.unsupported_history {
            return self.close("Muse Code sessions cannot fork or rewind. Start a new session.".into());
        }
        vec![self.request(Request::Initialize, "initialize", initialize::params(&["sessionMcp"]))]
    }

    fn project_trusted(&mut self, trusted: bool) {
        self.setup.trusted = trusted;
    }

    fn session_mcp(&mut self, mcp: crate::mcp_servers::SessionMcp) {
        self.setup.mcp = mcp;
    }

    fn app_http_discovery(&mut self, discovered: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.setup.discovered = Some(discovered);
    }

    fn startup_instructions(&mut self, instructions: crate::acp::StartupInstructions) {
        self.setup.set_memory(instructions);
    }

    fn wake_at(&self, _: tokio::time::Instant) -> Option<tokio::time::Instant> {
        (!self.closed).then(|| self.setup.wake_at()).flatten()
    }

    fn quiet(&mut self) -> Vec<Out> {
        if let Err(error) = self.setup.check_deadline() {
            return self.close(error);
        }
        if self.setup.retry_due() {
            return vec![self.check_inventory()];
        }
        vec![]
    }

    fn launch_model(&mut self, model: &str) {
        self.model = Some(model.into());
    }

    fn require_launch_model(&mut self, model: &str) {
        self.launch_model(model);
    }

    fn say_with_seq(&mut self, say: Say, seq: Option<i64>) -> Vec<Out> {
        if self.closed {
            return vec![];
        }
        match say {
            Say::User { text, images } => {
                self.queue
                    .push_back(Prompt::new(&text, images, seq.map(InputOrigin::Message)));
                self.next_turn()
            }
            Say::Steer {
                text,
                images,
                person,
                setup_authority,
            } => {
                let retry = QueuedTurn::steer(person, &text, setup_authority);
                let origin = seq.map(InputOrigin::Message);
                self.steer(Steer::FollowUp(Prompt::new(&text, images, origin), retry))
            }
            Say::LinkedSteer { seq, text, .. } => self.steer(Steer::Linked(
                Prompt::new(&text, vec![], Some(InputOrigin::Message(seq))),
                seq,
            )),
            Say::Interrupt { request } => self.interrupt(request),
            Say::Mode { request, mode } => match permission_profile(mode) {
                Some(profile) => {
                    self.modes.push_back((request, profile));
                    self.next_turn()
                }
                None => vec![ack(
                    request,
                    Some("Muse Code does not offer this permission mode.".into()),
                )],
            },
            Say::Inspect { request, field, .. } if field == "mcp" && self.session.is_some() => {
                let params = json!({"sessionId": self.session});
                vec![self.request(Request::Inventory(Some(request)), session::INVENTORY, params)]
            }
            Say::ForgetInspection { request } => {
                self.pending
                    .retain(|_, pending| !matches!(pending, Request::Inventory(Some(id)) if id == &request));
                vec![]
            }
            Say::Inspect { request, .. }
            | Say::Compact { request, .. }
            | Say::TaskStop { request, .. }
            | Say::TaskBackground { request, .. }
            | Say::TaskOutput { request, .. } => vec![Out::Answered {
                request_id: request,
                result: Err("Muse Code does not offer this action in Nexus.".into()),
            }],
            Say::Model { request, .. } | Say::Effort { request, .. } | Say::Fast { request, .. } => vec![ack(
                request,
                Some("Start a new Muse Code session to change this setting.".into()),
            )],
            Say::Allow {
                request_id,
                remember,
                answers,
                ..
            } => self.answer_card(&request_id, Ok((remember, answers))),
            Say::Deny { request_id, message } => self.answer_card(&request_id, Err(message)),
            Say::Rename { .. } => vec![],
        }
    }

    fn read(&mut self, line: &str) -> Vec<Out> {
        if self.closed {
            return vec![];
        }
        let line = self.setup.redact(line);
        match wire::decode(line.as_bytes()) {
            Some(Message::Response {
                id: Id::Number(id),
                result,
            }) => self.response(id, result),
            Some(Message::Request { id, method, params }) => self.server_request(id, &method, params),
            Some(Message::Notification { method, params }) => self.notify(&method, &params),
            None if self.session.is_none() && !line.trim().is_empty() => {
                self.close("Muse Code sent an invalid MSP message during setup. Restart the session.".into())
            }
            _ => vec![],
        }
    }
}

fn check_profile(state: &Value, requested: &str) -> Result<(), String> {
    match string(state, "profileId") {
        Some(profile) if profile == requested => Ok(()),
        Some(profile) => Err(format!(
            "Muse Code reported {profile} for {requested}. Check your Muse Code permission settings."
        )),
        None => Err(format!(
            "Muse Code did not confirm {requested}. Check your Muse Code permission settings."
        )),
    }
}

fn command_id() -> String {
    Uuid::now_v7().to_string()
}

pub(super) fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key].as_str().filter(|text| !text.is_empty())
}

fn send(frame: Value) -> Out {
    Out::Reply(frame.to_string())
}

fn notice(text: impl Into<String>) -> Out {
    Out::Event(WbEvent::notice(text))
}

fn ack(request_id: String, error: Option<String>) -> Out {
    Out::Ack { request_id, error }
}

fn raw_input(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod tests;
