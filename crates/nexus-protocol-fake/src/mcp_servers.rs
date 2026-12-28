//! The `mcpServers` operations: the person's own MCP servers on their computer.

use nexus_protocol::args::Empty;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::mcp_servers::{
    ChangeMcpServerArgs, McpRun, McpSecret, McpServer, McpServerChange, McpServerInput, McpServers,
};
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

fn fits(name: &str, others: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || others.contains(c))
}

/// The server as the list keeps it. `was`: the one it replaces.
fn read(input: McpServerInput, was: Option<&McpServer>) -> Result<McpServer, ErrorObject> {
    let name = input.name.trim().to_owned();
    if !fits(&name, "-_") || name.len() > 64 {
        return Err(refused("change.server.name", "Use letters, digits, - and _."));
    }
    let runs = match &input.runs {
        McpRun::Command { command, .. } => !command.trim().is_empty(),
        McpRun::Url { url } => url.starts_with("https://") || url.starts_with("http://"),
    };
    if !runs {
        return Err(refused("change.server.runs", "A server needs a command or a URL."));
    }
    let mut secrets: Vec<McpSecret> = Vec::new();
    for secret in input.secrets {
        let again = secrets
            .iter()
            .any(|other| other.name.eq_ignore_ascii_case(&secret.name));
        if again || !fits(&secret.name, "-_") {
            return Err(refused("change.server.secrets", "This is no name for a secret here."));
        }
        let kept = was
            .filter(|was| was.name == name)
            .is_some_and(|was| was.secrets.iter().any(|other| other.name == secret.name && other.saved));
        secrets.push(McpSecret {
            name: secret.name,
            saved: kept || secret.value.is_some_and(|value| !value.expose().is_empty()),
        });
    }
    Ok(McpServer {
        name,
        on: was.is_none_or(|was| was.on),
        runs: input.runs,
        secrets,
        problem: None,
    })
}

impl FakeServer {
    pub(crate) fn mcp_servers(&self, args: &Value) -> Answer {
        let Empty {} = parse(args)?;
        Ok(json!(McpServers {
            servers: self.mcp.clone()
        }))
    }

    pub(crate) fn change_mcp_server(&mut self, args: &Value) -> Answer {
        let ChangeMcpServerArgs { change, .. } = parse(args)?;
        let place = |name: &str| {
            let place = self.mcp.iter().position(|server| server.name == name);
            place.ok_or_else(|| refused("change.name", "There is no such server."))
        };
        let (at, input) = match change {
            McpServerChange::Remove { name } => {
                let at = place(&name)?;
                self.mcp.remove(at);
                return self.mcp_servers(&json!({}));
            }
            McpServerChange::Turn { name, on } => {
                let at = place(&name)?;
                self.mcp[at].on = on;
                return self.mcp_servers(&json!({}));
            }
            McpServerChange::Add { server } => (None, server),
            McpServerChange::Replace { name, server } => (Some(place(&name)?), server),
        };
        let server = read(input, at.map(|at| &self.mcp[at]))?;
        let taken = self
            .mcp
            .iter()
            .enumerate()
            .any(|(place, other)| Some(place) != at && other.name.eq_ignore_ascii_case(&server.name));
        if taken {
            return Err(refused("change.server.name", "Another server has this name."));
        }
        match at {
            Some(at) => self.mcp[at] = server,
            None => self.mcp.push(server),
        }
        self.mcp_servers(&json!({}))
    }
}
