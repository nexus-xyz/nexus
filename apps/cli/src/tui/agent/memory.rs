//! Native shared memory tools and startup instructions for the Nexus agent.

use std::{path::Path, sync::LazyLock};

use nexus_agent_memory::{
    Sharing,
    tools::{self, AGENT_ENV, SESSION_ENV, SHARING_ENV, Session, ToolNames},
};
use serde_json::{Value, json};

use super::{
    prompt::Host,
    tools::{Action, Ask, Decision, declined},
};

const AGENT: &str = "nexus";
static DEFINITIONS: LazyLock<[Value; tools::NAMES.len()]> = LazyLock::new(tools::definitions);

pub fn load(
    host: Host,
    workspace: &Path,
    session_id: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<Session> {
    match host {
        Host::Terminal => {}
        Host::Desktop if env(AGENT_ENV).as_deref() == Some(AGENT) => {}
        Host::Desktop | Host::Program => return None,
    }
    // A cloud copy normally reads all its notes. The launch can still turn memory off.
    if env(SHARING_ENV).is_some_and(|mode| Sharing::from_env_value(&mode) == Sharing::Off) {
        return None;
    }
    let session_id = env(SESSION_ENV)
        .or_else(|| session_id.map(String::from))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let session = Session::from_mcp_env(workspace, &|name| match name {
        AGENT_ENV => Some(AGENT.into()),
        SESSION_ENV => Some(session_id.clone()),
        name => env(name),
    })?;
    (session.sharing != Sharing::Off && session.store.enabled().ok()?).then_some(session)
}

pub fn append_startup(prompt: &mut String, workspace: &Path, session: &Session) {
    match session
        .store
        .launch_instructions(workspace, session.sharing, AGENT, ToolNames::Native, false)
    {
        Ok(notes) if !notes.is_empty() => {
            prompt.push_str("\n\n");
            prompt.push_str(&notes);
        }
        Ok(_) => {}
        Err(error) => eprintln!("Could not load shared memory: {error}"),
    }
}

pub fn specs() -> impl Iterator<Item = Value> {
    DEFINITIONS.iter().map(|spec| {
        json!({
            "type": "function",
            "function": {
                "name": spec["name"],
                "description": spec["description"],
                "parameters": spec["inputSchema"],
            }
        })
    })
}

pub fn run(
    session: &Session,
    name: &str,
    arguments: &str,
    ask: &mut dyn FnMut(Ask) -> Decision,
) -> Option<(String, Action)> {
    let spec = DEFINITIONS.iter().find(|spec| spec["name"] == name)?;
    let args: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let input = args.to_string();
    if spec["annotations"]["readOnlyHint"] != true
        && ask(Ask::Tool {
            name: name.into(),
            input: input.clone(),
        }) == Decision::Deny
    {
        return Some(declined(&format!("call {name}")));
    }
    let (output, error) = match session.call(name, &args) {
        Ok(output) => (output.to_string(), false),
        Err(error) => (error, true),
    };
    let result = if error {
        format!("Error: {output}")
    } else {
        output.clone()
    };
    Some((
        result,
        Action::Called {
            name: name.into(),
            input,
            output,
            error,
        },
    ))
}

#[cfg(test)]
#[path = "memory_tests.rs"]
pub(super) mod tests;
