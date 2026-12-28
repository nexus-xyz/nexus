use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use super::{Out, WbEvent, raw_input, string};
use crate::driver::cap;

#[derive(Default)]
pub(super) struct Items {
    drafts: HashMap<String, String>,
    reasoning: HashMap<String, BTreeMap<usize, String>>,
    tools: HashSet<String>,
    ended: HashSet<String>,
}

impl Items {
    pub(super) fn clear(&mut self) -> Vec<Out> {
        self.tools.clear();
        self.ended.clear();
        self.drafts
            .drain()
            .map(|(id, _)| Out::WithdrawDraft { id, parent: None })
            .chain(
                self.reasoning
                    .drain()
                    .filter_map(|(id, summary)| thinking(id, join_summary(summary))),
            )
            .collect()
    }

    pub(super) fn delta(&mut self, params: &Value) -> Vec<Out> {
        let (Some(id), Some(delta)) = (string(params, "itemId"), string(params, "delta")) else {
            return vec![];
        };
        let field = string(params, "field").unwrap_or("text");
        if field != "text" {
            if let Some(summary) = self.reasoning.get_mut(id)
                && let Some(index) = field.strip_prefix("summary.").and_then(|index| index.parse().ok())
            {
                summary.entry(index).or_default().push_str(delta);
            }
            return vec![];
        }
        let Some(text) = self.drafts.get_mut(id) else {
            return vec![];
        };
        text.push_str(delta);
        vec![Out::Delta {
            id: id.into(),
            text: text.clone(),
            parent: None,
        }]
    }

    pub(super) fn item(&mut self, method: &str, item: &Value) -> Vec<Out> {
        let Some(id) = string(item, "itemId") else {
            return vec![];
        };
        let done = method == "item/completed";
        if self.ended.contains(id) {
            // Muse can send the model-visible result after the rejected item's first terminal revision.
            if method == "item/updated" && string(item, "kind") == Some("toolCall") && item["visibleOutput"].is_string()
            {
                return vec![tool_result(id, item)];
            }
            return vec![];
        }
        if done {
            self.ended.insert(id.into());
        }
        let id = id.to_owned();
        let text = string(item, "text").unwrap_or_default().to_owned();
        match (string(item, "kind"), done) {
            (Some("agentMessage"), false) => {
                self.drafts.entry(id).or_insert(text);
                vec![]
            }
            (Some("agentMessage"), true) => {
                let streamed = self.drafts.remove(&id);
                if text.is_empty() {
                    streamed
                        .map(|_| Out::WithdrawDraft { id, parent: None })
                        .into_iter()
                        .collect()
                } else {
                    vec![Out::Event(WbEvent::Text { id, text, parent: None })]
                }
            }
            (Some("reasoning"), false) => {
                self.reasoning.entry(id).or_default();
                vec![]
            }
            (Some("reasoning"), true) => {
                let draft = self.reasoning.remove(&id).unwrap_or_default();
                let text = item["summary"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let text = if text.is_empty() { join_summary(draft) } else { text };
                thinking(id, text).into_iter().collect()
            }
            (Some("toolCall"), _) => {
                let mut out = Vec::new();
                if let Some(name) = string(item, "tool")
                    && self.tools.insert(id.clone())
                {
                    out.push(Out::Event(WbEvent::Tool {
                        id: id.clone(),
                        name: name.into(),
                        input: string(item, "args").map_or(Value::Null, raw_input),
                        parent: None,
                    }));
                }
                if done {
                    out.push(tool_result(&id, item));
                }
                out
            }
            _ => vec![],
        }
    }
}

fn join_summary(parts: BTreeMap<usize, String>) -> String {
    parts.into_values().collect::<Vec<_>>().join("\n\n")
}

fn thinking(id: String, text: String) -> Option<Out> {
    (!text.is_empty()).then_some(Out::Event(WbEvent::Thinking { id, text, parent: None }))
}

fn tool_result(id: &str, item: &Value) -> Out {
    let text = string(item, "visibleOutput")
        .or_else(|| string(item, "failureReason"))
        .unwrap_or_default();
    let (output, truncated) = cap(text.into());
    Out::Event(WbEvent::ToolResult {
        id: id.into(),
        output,
        truncated: truncated || item["truncated"].as_bool() == Some(true),
        is_error: string(item, "status") != Some("completed"),
        images: vec![],
        parent: None,
    })
}
