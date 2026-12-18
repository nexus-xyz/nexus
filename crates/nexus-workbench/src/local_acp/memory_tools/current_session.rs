use serde_json::{Value, json};

use crate::{
    Store, app_actions,
    linked::{OrchCode, OrchError},
    local_acp::Run,
    orchestra::actions::{DO, FIND},
};

const CURRENT: &str = "session.current";
const SUMMARY: &str = "Read this local ACP session's ID, title, and registered project ID.";

pub(super) enum Tool {
    Find,
    Read,
}

impl Tool {
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name {
            FIND => Some(Self::Find),
            DO => Some(Self::Read),
            _ => None,
        }
    }

    pub(super) fn call(self, run: &Run, store: &Store, args: &Value) -> Result<Value, OrchError> {
        let args = app_actions::args_object(args)?;
        match self {
            Self::Find => {
                let query = match args.get("query") {
                    Some(Value::String(query)) if args.len() == 1 => query.trim().to_ascii_lowercase(),
                    None if args.is_empty() => String::new(),
                    _ => {
                        return Err(OrchError::new(
                            OrchCode::BadInput,
                            "Supply only an optional text query.",
                        ));
                    }
                };
                let mut actions = Vec::new();
                if CURRENT.contains(&query) || SUMMARY.to_ascii_lowercase().contains(&query) {
                    actions.push(json!({"id": CURRENT, "summary": SUMMARY, "tier": "read", "args": no_args()}));
                }
                Ok(json!({"actions": actions}))
            }
            Self::Read => {
                if args.get("id").and_then(Value::as_str) != Some(CURRENT) {
                    return Err(OrchError::new(
                        OrchCode::UnknownAction,
                        "Call find_app_action for the available action.",
                    ));
                }
                if !args.iter().all(|(name, value)| {
                    name == "id" || name == "args" && value.as_object().is_some_and(|args| args.is_empty())
                }) {
                    return Err(OrchError::new(
                        OrchCode::BadInput,
                        "This action takes no target or arguments.",
                    ));
                }
                let session = run.current_thread(store)?;
                Ok(json!({"status": "done", "result": {
                    "id": session.id, "title": session.title, "projectId": session.project_id,
                }}))
            }
        }
    }
}

pub(super) fn definitions() -> [Value; 2] {
    [
        json!({
            "name": FIND,
            "description": "Find the current-session read available to this local ACP session.",
            "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": false},
        }),
        json!({
            "name": DO,
            "description": SUMMARY,
            "inputSchema": {
                "type": "object", "properties": {"id": {"const": CURRENT}, "args": no_args()},
                "required": ["id"], "additionalProperties": false,
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": false},
        }),
    ]
}

fn no_args() -> Value {
    json!({"type": "object", "additionalProperties": false})
}
