//! The MCP tool calls an agent has in flight: a call whose result is not in yet. A cloud machine's keep-awake counts
//! each one as work ([`crate::lease::Work::Mcp`]), under the person's `mcp` setting. An agent's own turn holds the
//! machine anyway while it waits for a call. A sub-agent's call also counts, so it shows in what keeps the machine
//! awake.
//!
//! A call is known by its tool's name: Claude Code names an MCP tool `mcp__<server>__<tool>`.

use std::collections::BTreeMap;

use crate::event::WbEvent;

/// One call in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// For the person: "the MCP tool create_issue on linear".
    pub(crate) label: String,
    /// When it started, epoch ms.
    pub(crate) since: i64,
}

/// A session's MCP calls in flight, by tool call id.
#[derive(Debug, Default)]
pub(crate) struct Calls(BTreeMap<String, Call>);

/// The label of tool `name`, when it is an MCP tool.
fn label(name: &str) -> Option<String> {
    let rest = name.strip_prefix("mcp__")?;
    Some(match rest.split_once("__") {
        Some((server, tool)) if !server.is_empty() && !tool.is_empty() => {
            format!("the MCP tool {tool} on {server}")
        }
        _ => format!("the MCP tool {rest}"),
    })
}

impl Calls {
    /// Follows one event of the session's log at `now` (epoch ms): a call starts or its result comes in. A turn's end
    /// ends the calls left open: no result comes for them.
    pub(crate) fn observe(&mut self, event: &WbEvent, now: i64) {
        match event {
            WbEvent::Tool { id, name, .. } => {
                if let Some(label) = label(name) {
                    self.0.insert(id.clone(), Call { label, since: now });
                }
            }
            WbEvent::ToolResult { id, .. } => {
                self.0.remove(id);
            }
            WbEvent::TurnEnd { .. } => self.0.clear(),
            _ => {}
        }
    }

    /// The calls in flight, oldest first.
    pub(crate) fn open(&self) -> Vec<&Call> {
        let mut open: Vec<&Call> = self.0.values().collect();
        open.sort_by_key(|call| call.since);
        open
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tool(id: &str, name: &str) -> WbEvent {
        WbEvent::Tool {
            id: id.into(),
            name: name.into(),
            input: json!({}),
            parent: None,
        }
    }

    #[test]
    fn an_mcp_call_is_in_flight_until_its_result_or_its_turns_end() {
        let mut calls = Calls::default();
        calls.observe(&tool("t1", "mcp__linear__create_issue"), 10);
        calls.observe(&tool("t2", "Bash"), 11);
        calls.observe(&tool("t3", "mcp__slow"), 12);
        let labels: Vec<&str> = calls.open().iter().map(|call| call.label.as_str()).collect();
        assert_eq!(labels, ["the MCP tool create_issue on linear", "the MCP tool slow"]);
        calls.observe(
            &WbEvent::ToolResult {
                id: "t1".into(),
                output: String::new(),
                images: Vec::new(),
                is_error: false,
                truncated: false,
                parent: None,
            },
            20,
        );
        assert_eq!(calls.open().len(), 1);
        assert_eq!(calls.open()[0].since, 12);
    }
}
