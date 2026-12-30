//! The agent's tools, and the requests that wait for one of the owner's apps.

use nexus_protocol::args::{AnswerUiRequestArgs, ListSessionToolsArgs};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Feature;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Effect, parse};
use crate::text;
use crate::workspace::page;

/// A tool that waits for an app. Its prompt, when it has one, has the same id.
#[derive(Debug, Clone)]
pub struct UiWait {
    session: String,
    /// The `uiRequest` payload.
    request: Value,
    deadline: u64,
}

impl UiWait {
    /// Whether it waits for a person, as an open prompt.
    fn prompts(&self) -> bool {
        opens_prompt(&self.request)
    }
}

fn opens_prompt(ui: &Value) -> bool {
    serde_json::from_value::<Feature>(ui["feature"].clone()).is_ok_and(|feature| feature.opens_prompt())
}

impl FakeServer {
    /// Whether this connection is the owner's Nexus app and offers the feature.
    pub(crate) fn offers(&self, feature: &str) -> bool {
        self.helloed && !self.guest && !self.third_party && self.offered.iter().any(|offered| offered == feature)
    }

    pub(crate) fn list_tools(&self, args: &Value) -> Result<Value, ErrorObject> {
        let args: ListSessionToolsArgs = parse(args)?;
        let tools: Vec<Value> = self
            .session(&args.session)?
            .tools
            .iter()
            .map(|tool| {
                let available = tool.requires.iter().all(|feature| self.offers(feature));
                let mut answer = json!({"name": tool.name, "requires": tool.requires, "available": available});
                if let Some(server) = &tool.server {
                    answer["server"] = server.clone().into();
                }
                answer
            })
            .collect();
        let (tools, next) = page(tools, args.cursor.as_deref(), args.limit, self.limits.tools)?;
        Ok(json!({"tools": tools, "next": next}))
    }

    /// A tool asks an app: an open prompt when a person must act, and a `uiRequest` to an app that offers the feature.
    pub(crate) fn ask_app(&mut self, session: &str, ui: &Value) {
        let event = json!({
            "kind": "approval",
            "requestId": ui["id"],
            "toolUseId": null,
            "tool": ui["command"],
            "input": ui["args"],
            "description": ui["summary"],
            "suggestions": [],
            "feature": ui["feature"],
        });
        if opens_prompt(ui) && self.store(session, event, None).is_err() {
            return;
        }
        let request = json!({
            "id": ui["id"], "session": session, "feature": ui["feature"], "command": ui["command"], "args": ui["args"],
        });
        self.ui_waits.push(UiWait {
            session: session.to_owned(),
            request: request.clone(),
            deadline: self.clock + ui["waitMs"].as_u64().unwrap_or(600_000),
        });
        self.send_request(request);
    }

    /// The requests that still wait, for an app that connects.
    pub(crate) fn send_waiting_requests(&mut self) {
        let requests: Vec<Value> = self.ui_waits.iter().map(|wait| wait.request.clone()).collect();
        for request in requests {
            self.send_request(request);
        }
    }

    fn send_request(&mut self, request: Value) {
        if self.offers(&text(&request, "feature")) {
            self.push(json!({"event": "uiRequest", "payload": request}), None, None);
        }
    }

    /// The app did the work. The answer goes to the engine only: the event that closes the prompt does not hold it.
    pub(crate) fn answer_request(&mut self, args: &Value, after: &mut Vec<Effect>) -> Result<Value, ErrorObject> {
        let args: AnswerUiRequestArgs = parse(args)?;
        let Some(at) = self.ui_waits.iter().position(|wait| wait.request["id"] == args.request) else {
            let message = format!("Request {} is not open.", args.request);
            return Err(ErrorObject::new("prompt_not_open", message).with_param("request"));
        };
        self.must_offer(&text(&self.ui_waits[at].request, "feature"))?;
        let wait = self.ui_waits.remove(at);
        if wait.prompts() {
            after.push(match args.error {
                Some(_) => closed(&wait, "deny", Some("ui_failed")),
                None => closed(&wait, "allow", None),
            });
        }
        Ok(json!({}))
    }

    pub(crate) fn must_offer(&self, feature: &str) -> Result<(), ErrorObject> {
        if self.offers(feature) {
            return Ok(());
        }
        let message = format!("Only the owner's Nexus app that offers {feature} may answer this.");
        Err(ErrorObject::new("feature_required", message))
    }

    /// The request is over: its prompt got an answer, or its session went away.
    pub(crate) fn forget_requests(&mut self, over: impl Fn(&str, &str) -> bool) {
        self.ui_waits
            .retain(|wait| !over(&wait.session, &text(&wait.request, "id")));
    }

    /// Closes the prompts whose tool waited long enough. The tool gets `ui_unavailable`.
    pub(crate) fn end_waits(&mut self) {
        let now = self.clock;
        let (ended, waiting): (Vec<UiWait>, Vec<UiWait>) = std::mem::take(&mut self.ui_waits)
            .into_iter()
            .partition(|wait| wait.deadline <= now);
        self.ui_waits = waiting;
        for wait in ended.iter().filter(|wait| wait.prompts()) {
            self.run(closed(wait, "deny", Some("ui_unavailable")));
        }
    }
}

fn closed(wait: &UiWait, decision: &str, message: Option<&str>) -> Effect {
    Effect::Store {
        session: wait.session.clone(),
        event: json!({
            "kind": "approvalResolved", "requestId": wait.request["id"], "decision": decision, "message": message,
        }),
        turn: None,
    }
}
