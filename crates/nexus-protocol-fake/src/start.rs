//! Starting a session: the fake's start resolver, `createSession` and the uploads that come before it.

use nexus_protocol::args::UploadAttachmentArgs;
use nexus_protocol::conformance::{SetupStart, SetupWorkspace};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{CreateSessionArgs, StartIntent};
use serde_json::{Map, Value, json};

use crate::FakeServer;
use crate::calls::{Effect, parse};
use crate::engine::Session;
use crate::workspace::Workspace;

/// The fields with a list of choices, `agent` before `model`, whose list depends on it.
const LISTED: [&str; 8] = [
    "where", "agent", "model", "effort", "mode", "provider", "worktree", "base",
];

type Answer = Result<Value, ErrorObject>;

impl FakeServer {
    pub(crate) fn resolve_start(&self, args: &Value) -> Answer {
        let _: StartIntent = parse(args)?;
        resolve(&self.start, args, self.third_party)
    }

    pub(crate) fn create_session(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let CreateSessionArgs { intent, .. } = parse(args)?;
        if intent.text.is_empty() && intent.attachments.is_empty() {
            let error = ErrorObject::new("invalid_request", "A session starts with a message or an attachment.");
            return Err(error.with_param("text"));
        }
        let start = resolve(&self.start, args, self.third_party)?["start"].take();
        if !intent.attachments.iter().all(|id| self.attachments.contains(id)) {
            return Err(refused("attachments"));
        }
        let (id, turn) = (
            format!("cs_{}", self.session_counter),
            format!("tu_{}", self.turn_counter),
        );
        self.session_counter += 1;
        self.turn_counter += 1;
        let now = self.now();
        let row = json!({
            "id": id, "kind": "code", "title": intent.text, "state": "running", "where": start["where"]["value"],
            "org": null, "project": intent.project, "agent": start["agent"]["value"],
            "model": start["model"]["value"], "parent": null, "archived": false, "createdAt": now, "updatedAt": now,
        });
        let workspace = Workspace::new(&SetupWorkspace::default(), &now);
        let mut session = Session::new(row.as_object().cloned().unwrap_or_default(), workspace);
        session
            .turns
            .insert(turn.clone(), json!({"id": turn, "state": "queued"}));
        let row = session.row();
        self.sessions.insert(id.clone(), session);
        after.push(Effect::Store {
            session: id.clone(),
            event: json!({"kind": "user", "text": intent.text}),
            turn: None,
        });
        after.push(Effect::Store {
            session: id,
            event: json!({"kind": "turnStart", "turnId": turn}),
            turn: Some(turn.clone()),
        });
        Ok(json!({"row": row, "start": start, "turn": turn}))
    }

    /// The last chunk gives the attachment its id.
    pub(crate) fn upload(&mut self, args: &Value) -> Answer {
        let args: UploadAttachmentArgs = parse(args)?;
        if let Some(session) = &args.session {
            self.session(session)?;
        }
        self.keep_chunk(&args)?;
        if !args.done {
            return Ok(json!({"attachment": null}));
        }
        let id = format!("at_{}", self.attachment_counter);
        self.attachment_counter += 1;
        self.attachments.insert(id.clone());
        self.upload_ends(&args, &id);
        Ok(json!({"attachment": id}))
    }
}

/// `{start, choices}` for an intent.
fn resolve(setup: &SetupStart, intent: &Value, third_party: bool) -> Answer {
    let project = asked(intent, "project").and_then(Value::as_str);
    let mut sources = vec![("person", &setup.person)];
    if let Some(project) = project {
        let settings = setup.projects.get(project).ok_or_else(|| refused("project"))?;
        sources.insert(0, ("project", settings));
    }
    let mut start = Map::new();
    let mut choices = Map::new();
    for field in LISTED {
        // With no project there is no repository, so no worktree and no branch.
        let known = match field {
            "worktree" if project.is_none() => vec![json!(false)],
            "base" if project.is_none() => Vec::new(),
            _ => known(setup, field, &start),
        };
        let allowed: Vec<Value> = known
            .iter()
            .filter(|value| {
                let within = |limits: &std::collections::BTreeMap<String, Vec<Value>>| {
                    limits.get(field).is_none_or(|limit| limit.contains(value))
                };
                within(&setup.policy) && (!third_party || within(&setup.app))
            })
            .cloned()
            .collect();
        // Any branch of the repository can be a base, also one that the list has no room for.
        let may = |value: &Value| allowed.contains(value) || (field == "base" && setup.more_bases);
        let chosen = match asked(intent, field) {
            // A branch to start from means nothing in the project's own folder.
            Some(_) if field == "base" && !worktree(&start) => return Err(refused(field)),
            None if field == "base" && !worktree(&start) => (Value::Null, "default"),
            Some(value) if may(value) => (value.clone(), "asked"),
            Some(_) => return Err(refused(field)),
            None => {
                let named = || sources.iter().filter_map(|(from, map)| Some((map.get(field)?, *from)));
                let first = allowed
                    .first()
                    .filter(|_| named().any(|(value, _)| known.contains(value)));
                named()
                    .find(|(value, _)| may(value))
                    .or_else(|| first.map(|value| (value, "policy")))
                    .map_or((Value::Null, "default"), |(value, from)| (value.clone(), from))
            }
        };
        let chosen = match (field, chosen) {
            ("worktree", (Value::Null, from)) => (json!(false), from),
            ("where", (Value::Null, from)) => (json!({"kind": "local"}), from),
            (_, chosen) => chosen,
        };
        start.insert(field.into(), json!({"value": chosen.0, "from": chosen.1}));
        let list = allowed.into_iter().map(|value| match field {
            "worktree" => value,
            "where" => json!({"value": value, "name": value.get("machine").unwrap_or(&value["kind"])}),
            _ => json!({"value": value, "name": value}),
        });
        choices.insert(field.into(), list.collect());
    }
    for field in ["branch", "review"] {
        let value = asked(intent, field);
        let nowhere = match field {
            "branch" => !worktree(&start),
            _ => project.is_none(),
        };
        if value.is_some() && nowhere {
            return Err(refused(field));
        }
        let from = if value.is_some() { "asked" } else { "default" };
        start.insert(field.into(), json!({"value": value, "from": from}));
    }
    choices.insert("moreBases".into(), (setup.more_bases && project.is_some()).into());
    Ok(json!({"start": start, "choices": choices}))
}

/// The values there are for a field. The models are those of the start's agent.
fn known(setup: &SetupStart, field: &str, start: &Map<String, Value>) -> Vec<Value> {
    let list = setup.choices.get(field);
    let list = if field == "model" {
        let agent = start["agent"]["value"].as_str().unwrap_or_default();
        list.and_then(|models| models.get(agent))
    } else {
        list
    };
    list.and_then(Value::as_array).cloned().unwrap_or_default()
}

fn asked<'a>(intent: &'a Value, field: &str) -> Option<&'a Value> {
    intent.get(field).filter(|value| !value.is_null())
}

fn worktree(start: &Map<String, Value>) -> bool {
    start.get("worktree").is_some_and(|field| field["value"] == true)
}

fn refused(field: &str) -> ErrorObject {
    ErrorObject::new("start_refused", format!("A new session may not use this {field}.")).with_param(field)
}
