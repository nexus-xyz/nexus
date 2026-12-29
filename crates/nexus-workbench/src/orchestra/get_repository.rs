//! `get_repository`: an agent on a cloud machine fetches one of its project's repositories when its task needs it
//! ([`crate::cloud_setup::Later`]). Offered only on a machine that did not clone them all at boot.

use serde_json::{Map, Value, json};

use crate::Workbench;

pub const NAME: &str = "get_repository";

pub(crate) fn definition() -> Value {
    json!({
        "name": NAME,
        "title": "Get a repository of this project",
        "description": "This project's repositories are not all on this machine: only the first one is cloned at the \
            start. Fetches one of the others into its folder on its base branch, installs its dependencies, and returns \
            its path and its AGENTS.md or CLAUDE.md. Call it at any time, before you read or change a repository that \
            may not be here. For one that is here it changes nothing and waits for an install that runs. Without a \
            repository it lists the project's repositories.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "repository": {"type": "string",
                    "description": "Its folder name, or owner/name. Omit it to list the project's repositories."}
            },
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true}
    })
}

fn answer(text: String, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

pub(crate) async fn call(workbench: &Workbench, args: &Map<String, Value>) -> Value {
    let Some(later) = workbench.later_repositories() else {
        return answer("This machine has every repository of its project already.".into(), true);
    };
    let name = match args.get("repository") {
        None | Some(Value::Null) => return answer(json!({"repositories": later.list()}).to_string(), false),
        Some(Value::String(name)) => name,
        Some(_) => return answer("repository is a folder name or owner/name.".into(), true),
    };
    match later.get(name).await {
        Ok(got) => answer(got.for_agent(), false),
        Err(why) => answer(why, true),
    }
}
