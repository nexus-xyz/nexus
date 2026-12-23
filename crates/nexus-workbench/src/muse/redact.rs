use serde_json::Value;

use crate::mcp_servers::SessionMcp;

#[derive(Default)]
pub(crate) struct Redactor(Vec<String>);

impl Redactor {
    pub(crate) fn new(mcp: &SessionMcp) -> Self {
        let entries = mcp
            .servers
            .iter()
            .flat_map(|server| [&server["headers"], &server["env"]]);
        let mut values: Vec<_> = entries
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(|entry| entry["value"].as_str())
            .flat_map(|value| [value, value.strip_prefix("Bearer ").unwrap_or_default()])
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect();
        values.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        values.dedup();
        Self(values)
    }

    pub(super) fn frame(&self, value: &mut Value) {
        match value {
            Value::String(text) => self.text(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.frame(item)),
            Value::Object(fields) => {
                *fields = std::mem::take(fields)
                    .into_iter()
                    .map(|(mut key, mut value)| {
                        self.text(&mut key);
                        self.frame(&mut value);
                        (key, value)
                    })
                    .collect();
            }
            _ => {}
        }
    }

    fn text(&self, text: &mut String) {
        if self.0.iter().any(|value| text.contains(value)) {
            let clean = self.stderr(&mut Vec::new(), text.as_bytes(), true);
            *text = String::from_utf8_lossy(&clean).into_owned();
        }
    }

    /// Retain a suffix only while it could still complete a secret on the next read.
    pub(crate) fn stderr(&self, pending: &mut Vec<u8>, bytes: &[u8], eof: bool) -> Vec<u8> {
        pending.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut rest = pending.as_slice();
        while let Some((&first, tail)) = rest.split_first() {
            let matched = self
                .0
                .iter()
                .find(|value| rest.starts_with(value.as_bytes()) || (!eof && value.as_bytes().starts_with(rest)));
            if let Some(value) = matched {
                if rest.len() < value.len() {
                    break;
                }
                out.extend_from_slice(b"[redacted]");
                rest = &rest[value.len()..];
            } else {
                out.push(first);
                rest = tail;
            }
        }
        let consumed = pending.len() - rest.len();
        pending.drain(..consumed);
        out
    }
}
