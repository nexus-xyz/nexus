use std::borrow::Cow;
use std::sync::Arc;

use serde_json::Value;

const MARKER: &str = "[redacted]";

#[derive(Clone, Default)]
pub(super) struct Redactor {
    values: Vec<Arc<str>>,
}

impl Redactor {
    pub(super) fn remember(&mut self, value: &str) {
        if value.chars().take(8).count() < 8 || self.values.iter().any(|known| known.as_ref() == value) {
            return;
        }
        let index = self.values.partition_point(|known| known.len() >= value.len());
        self.values.insert(index, Arc::from(value));
    }

    fn text(&self, text: &str) -> Option<String> {
        let mut matches: Vec<_> = self
            .values
            .iter()
            .flat_map(|value| {
                text.match_indices(value.as_ref())
                    .map(|(start, found)| (start, start + found.len()))
            })
            .collect();
        if matches.is_empty() {
            return None;
        }
        // Merge overlapping matches in the original text. Never search the inserted markers.
        matches.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
        let mut redacted = String::with_capacity(text.len());
        let mut end = 0;
        for (start, next) in matches {
            if start >= end {
                redacted.push_str(&text[end..start]);
                redacted.push_str(MARKER);
            }
            end = end.max(next);
        }
        redacted.push_str(&text[end..]);
        Some(redacted)
    }

    fn json(&self, value: &mut Value, parse_text_json: bool) -> bool {
        match value {
            Value::String(text) => {
                // Some tools return a JSON object or array as their text output.
                if parse_text_json
                    && text.trim_start().starts_with(['{', '['])
                    && let Ok(mut output) = serde_json::from_str(text)
                    && self.json(&mut output, false)
                {
                    let output = output.to_string();
                    *text = self.text(&output).unwrap_or(output);
                    true
                } else if let Some(redacted) = self.text(text) {
                    *text = redacted;
                    true
                } else {
                    false
                }
            }
            Value::Array(items) => {
                let mut changed = false;
                for item in items {
                    changed |= self.json(item, parse_text_json);
                }
                changed
            }
            Value::Object(fields) => {
                let mut renamed = Vec::new();
                let mut changed = false;
                for (name, item) in fields.iter_mut() {
                    changed |= self.json(item, parse_text_json);
                    if let Some(redacted) = self.text(name) {
                        renamed.push((name.clone(), redacted));
                    }
                }
                for (name, redacted) in renamed {
                    if let Some(item) = fields.shift_remove(&name) {
                        fields.entry(redacted).or_insert(item);
                    }
                    changed = true;
                }
                changed
            }
            _ => false,
        }
    }

    pub(super) fn body<'a>(&self, body: &'a str) -> Cow<'a, str> {
        if self.values.is_empty() {
            return Cow::Borrowed(body);
        }
        match serde_json::from_str(body) {
            Ok(mut event) => {
                if self.json(&mut event, true) {
                    return Cow::Owned(event.to_string());
                }
                Cow::Borrowed(body)
            }
            Err(_) => self.text(body).map_or(Cow::Borrowed(body), Cow::Owned),
        }
    }
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
