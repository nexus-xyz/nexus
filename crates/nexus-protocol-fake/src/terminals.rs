//! The fake engine's terminals. A terminal echoes what the person writes to it, and a scenario writes the rest.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::terminals::TerminalChange;
use serde_json::{Value, json};

/// One terminal, with the last bytes of its output.
#[derive(Debug, Clone)]
pub struct Terminal {
    pub id: String,
    kind: String,
    title: String,
    state: String,
    size: (u16, u16),
    driver: &'static str,
    private: bool,
    created_at: String,
    exit_code: Option<i32>,
    kept: Vec<u8>,
    /// The bytes before `kept` that are gone.
    dropped: u64,
}

impl Terminal {
    pub fn new(id: &str, kind: &str, state: &str, size: (u16, u16), at: &str) -> Self {
        Terminal {
            id: id.to_owned(),
            kind: kind.to_owned(),
            title: kind.to_owned(),
            state: state.to_owned(),
            size,
            driver: if kind == "shell" { "person" } else { "agent" },
            private: false,
            created_at: at.to_owned(),
            exit_code: None,
            kept: Vec::new(),
            dropped: 0,
        }
    }

    pub fn head(&self) -> u64 {
        self.dropped + self.kept.len() as u64
    }

    /// Not ended. A command that waits for the person counts.
    pub fn is_open(&self) -> bool {
        matches!(self.state.as_str(), "awaitingUser" | "starting" | "running")
    }

    pub fn exit(&self) -> Value {
        json!({"terminal": self.id, "exitCode": self.exit_code})
    }

    pub fn view(&self) -> Value {
        let mut view = json!({
            "id": self.id,
            "kind": self.kind,
            "title": self.title,
            "state": self.state,
            "cols": self.size.0,
            "rows": self.size.1,
            "driver": self.driver,
            "private": self.private,
            "head": self.head(),
            "createdAt": self.created_at,
        });
        if let Some(code) = self.exit_code {
            view["exitCode"] = code.into();
        }
        view
    }

    /// Adds output, and drops the oldest bytes over `most`.
    pub fn print(&mut self, bytes: &[u8], most: u32) {
        self.kept.extend_from_slice(bytes);
        let over = self.kept.len().saturating_sub(most as usize);
        self.kept.drain(..over);
        self.dropped += over as u64;
    }

    /// The `terminalOutput` payloads from a cursor to the end, each with the cursor after it.
    pub fn output(&self, after: u64, most: u32) -> Vec<Value> {
        let start = after.max(self.dropped);
        let bytes = &self.kept[usize::try_from(start - self.dropped)
            .unwrap_or(usize::MAX)
            .min(self.kept.len())..];
        let mut at = start;
        let mut out = Vec::new();
        for chunk in bytes.chunks(most.max(1) as usize) {
            let truncated = at == start && after < start;
            out.push(json!({"terminal": self.id, "at": at, "data": STANDARD.encode(chunk), "truncated": truncated}));
            at += chunk.len() as u64;
        }
        out
    }

    pub fn end(&mut self, state: &str, code: Option<i32>) {
        self.state = state.to_owned();
        self.exit_code = code;
    }

    /// Refuses what only a running terminal takes, such as keys.
    pub fn running(&mut self) -> Result<&mut Self, ErrorObject> {
        if self.state == "running" {
            return Ok(self);
        }
        Err(self.wrong_state())
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.size = (cols, rows);
    }

    fn wrong_state(&self) -> ErrorObject {
        let message = format!("Terminal {} is {}.", self.id, self.state);
        ErrorObject::new("terminal_wrong_state", message).with_param("terminal")
    }

    pub fn change(&mut self, change: &TerminalChange) -> Result<(), ErrorObject> {
        let command = self.kind == "command";
        let (waits, runs) = (
            command && self.state == "awaitingUser",
            command && self.state == "running",
        );
        match change {
            TerminalChange::Rename { title } => self.title = title.clone(),
            TerminalChange::Run { command } if waits => {
                self.state = "running".into();
                if let Some(command) = command {
                    self.title = command.clone();
                }
            }
            TerminalChange::Decline if waits => self.end("declined", None),
            TerminalChange::Stop if runs => self.end("interrupted", None),
            TerminalChange::Take if runs => self.driver = "person",
            TerminalChange::Return if runs && !self.private => self.driver = "agent",
            TerminalChange::Hide if runs => {
                self.private = true;
                self.driver = "person";
            }
            TerminalChange::Share if command && self.private => self.private = false,
            _ => return Err(self.wrong_state()),
        }
        Ok(())
    }
}
