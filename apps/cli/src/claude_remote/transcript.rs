//! What the run reads from Claude Code's transcript while an approval waits: the tool calls, their results, and the
//! person's interrupts. A permission hook does not say which call it asks about, and Claude Code tells it nothing when
//! the person answers in the terminal. The call's result in the transcript says that, and how.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::PathBuf;

use serde_json::Value;

/// How far back a transcript is read when the run first opens it: the call an approval asks about is recent.
const BACK: u64 = 2 * 1024 * 1024;
/// How many unanswered calls are kept. Older ones never get an approval.
const KEPT: usize = 256;

/// One thing the transcript says.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// Claude asked to run a tool.
    Call { id: String, tool: String, input: Value },
    /// A call ended. `denied`: it never ran, because someone said no or the turn was interrupted.
    Result { id: String, denied: bool },
    /// The person interrupted the turn.
    Interrupted,
}

/// The things one transcript line says. Sub-agents' lines (`isSidechain`) are left out.
pub fn seen(line: &Value, out: &mut Vec<Seen>) {
    if line.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let content = line.pointer("/message/content");
    match line.get("type").and_then(Value::as_str) {
        Some("assistant") => {
            for block in content.and_then(Value::as_array).into_iter().flatten() {
                if block.get("type").and_then(Value::as_str) == Some("tool_use")
                    && let (Some(id), Some(tool)) = (
                        block.get("id").and_then(Value::as_str),
                        block.get("name").and_then(Value::as_str),
                    )
                {
                    out.push(Seen::Call {
                        id: id.into(),
                        tool: tool.into(),
                        input: block.get("input").cloned().unwrap_or(Value::Null),
                    });
                }
            }
        }
        Some("user") => match content {
            Some(Value::String(text)) if interrupt(text) => out.push(Seen::Interrupted),
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    match block.get("type").and_then(Value::as_str) {
                        Some("tool_result") => {
                            let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else {
                                continue;
                            };
                            let failed = block.get("is_error").and_then(Value::as_bool) == Some(true);
                            out.push(Seen::Result {
                                id: id.into(),
                                denied: failed && refused(&text_of(block.get("content"))),
                            });
                        }
                        Some("text") if block.get("text").and_then(Value::as_str).is_some_and(interrupt) => {
                            out.push(Seen::Interrupted)
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn interrupt(text: &str) -> bool {
    text.trim_start().starts_with("[Request interrupted by user")
}

/// Whether a failed call's output is Claude Code's refusal, not the tool's own error.
fn refused(output: &str) -> bool {
    [
        "doesn't want to proceed",
        "doesn't want to take this action",
        "The tool use was rejected",
        "Permission to use",
        "[Request interrupted by user",
    ]
    .iter()
    .any(|words| output.contains(words))
}

fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// A transcript, read as it grows. It keeps the calls that have no result yet, so an approval can find its call.
pub struct Transcript {
    path: PathBuf,
    /// Where the next read starts; None until the file was first opened.
    offset: Option<u64>,
    /// Calls with no result yet: id → (tool, input), oldest first.
    open: Vec<(String, String, Value)>,
}

impl Transcript {
    pub fn new(path: PathBuf) -> Transcript {
        Transcript {
            path,
            offset: None,
            open: Vec::new(),
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Reads every complete line written since the last read. A file that is missing or cut short reads as nothing.
    pub fn read(&mut self) -> Vec<Seen> {
        let mut out = Vec::new();
        let Ok(mut file) = std::fs::File::open(&self.path) else {
            return out;
        };
        let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        let (start, aligned) = match self.offset {
            Some(offset) if offset <= len => (offset, true),
            Some(_) => (0, true),
            None => (len.saturating_sub(BACK), len <= BACK),
        };
        if file.seek(SeekFrom::Start(start)).is_err() {
            return out;
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            return out;
        }
        let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
            self.offset = Some(start);
            return out;
        };
        // A read that starts inside the file starts at its next line.
        let first = if aligned {
            0
        } else {
            bytes.iter().position(|byte| *byte == b'\n').map_or(end, |at| at + 1)
        };
        for line in bytes[first..end].split(|byte| *byte == b'\n') {
            if let Ok(line) = serde_json::from_slice::<Value>(line) {
                seen(&line, &mut out);
            }
        }
        self.offset = Some(start + end as u64 + 1);
        for item in &out {
            match item {
                Seen::Call { id, tool, input } => {
                    self.open.push((id.clone(), tool.clone(), input.clone()));
                    if self.open.len() > KEPT {
                        self.open.remove(0);
                    }
                }
                Seen::Result { id, .. } => self.open.retain(|(open, _, _)| open != id),
                Seen::Interrupted => {}
            }
        }
        out
    }

    /// The newest unanswered call of `tool` with `input` that `taken` does not hold already.
    pub fn call(&self, tool: &str, input: &Value, taken: &dyn Fn(&str) -> bool) -> Option<String> {
        self.open
            .iter()
            .rev()
            .find(|(id, name, asked)| name == tool && asked == input && !taken(id))
            .map(|(id, _, _)| id.clone())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn lines(values: &[Value]) -> String {
        values.iter().map(|value| format!("{value}\n")).collect()
    }

    #[test]
    fn calls_results_and_interrupts_are_read_and_a_refusal_is_told_from_a_failure() {
        let mut out = Vec::new();
        seen(
            &json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "running it"},
                {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {"command": "ls"}}]}}),
            &mut out,
        );
        seen(
            &json!({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": "toolu_1", "is_error": true, "content": "ls: no such file"},
                {"type": "tool_result", "tool_use_id": "toolu_2", "is_error": true,
                 "content": [{"type": "text", "text": "The user doesn't want to proceed with this tool use."}]},
                {"type": "tool_result", "tool_use_id": "toolu_3", "content": "ok"}]}}),
            &mut out,
        );
        seen(
            &json!({"type": "user", "message": {"content": "[Request interrupted by user]"}}),
            &mut out,
        );
        seen(
            &json!({"type": "assistant", "isSidechain": true, "message": {"content": [
                {"type": "tool_use", "id": "toolu_9", "name": "Bash", "input": {}}]}}),
            &mut out,
        );
        assert_eq!(
            out,
            vec![
                Seen::Call {
                    id: "toolu_1".into(),
                    tool: "Bash".into(),
                    input: json!({"command": "ls"})
                },
                Seen::Result {
                    id: "toolu_1".into(),
                    denied: false
                },
                Seen::Result {
                    id: "toolu_2".into(),
                    denied: true
                },
                Seen::Result {
                    id: "toolu_3".into(),
                    denied: false
                },
                Seen::Interrupted,
            ]
        );
    }

    #[test]
    fn a_transcript_is_read_as_it_grows_and_finds_an_open_call() {
        let dir = std::env::temp_dir().join(format!("nexus-transcript-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("t.jsonl");
        let call = |id: &str, command: &str| {
            json!({"type": "assistant", "message": {"content": [
                {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}]}})
        };
        std::fs::write(&path, lines(&[call("toolu_1", "ls"), call("toolu_2", "ls")])).expect("write");
        let mut transcript = Transcript::new(path.clone());
        assert_eq!(transcript.read().len(), 2);
        let none = |_: &str| false;
        assert_eq!(
            transcript.call("Bash", &json!({"command": "ls"}), &none).as_deref(),
            Some("toolu_2")
        );
        let taken = |id: &str| id == "toolu_2";
        assert_eq!(
            transcript.call("Bash", &json!({"command": "ls"}), &taken).as_deref(),
            Some("toolu_1")
        );
        // A line still being written waits for its end.
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).expect("open");
        use std::io::Write as _;
        file.write_all(br#"{"type": "user", "message": {"content": [{"type": "tool_result", "#)
            .expect("half");
        assert!(transcript.read().is_empty());
        file.write_all(b"\"tool_use_id\": \"toolu_2\", \"content\": \"ok\"}]}}\n")
            .expect("rest");
        assert_eq!(
            transcript.read(),
            vec![Seen::Result {
                id: "toolu_2".into(),
                denied: false
            }]
        );
        assert_eq!(
            transcript.call("Bash", &json!({"command": "ls"}), &none).as_deref(),
            Some("toolu_1")
        );
        assert_eq!(transcript.call("Edit", &json!({"command": "ls"}), &none), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
