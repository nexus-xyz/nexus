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
    command: Option<String>,
    background: bool,
    /// The agent got the result of the last `share`.
    shared: bool,
    started_at: Option<String>,
    ended_at: Option<String>,
    /// Closed after it ended. `restore` brings it back.
    pub off_the_list: bool,
    /// What the agent typed in it.
    pub agent_inputs: Vec<String>,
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
            driver: match kind == "shell" || state == "awaitingUser" {
                true => "person",
                false => "agent",
            },
            private: false,
            created_at: at.to_owned(),
            exit_code: None,
            command: None,
            background: false,
            shared: false,
            started_at: (state == "running").then(|| at.to_owned()),
            ended_at: None,
            off_the_list: false,
            agent_inputs: Vec::new(),
            kept: Vec::new(),
            dropped: 0,
        }
    }

    /// Sets the command it runs, which is its title too.
    pub fn runs(&mut self, command: Option<&str>) {
        if let Some(command) = command {
            self.command = Some(command.to_owned());
            self.title = command.to_owned();
        }
    }

    /// The person opened it. The agent waits for no command of theirs.
    pub fn opened(&mut self, command: Option<&str>) {
        self.runs(command);
        self.driver = "person";
        self.background = self.kind == "command" && command.is_some();
    }

    pub fn is_ended_command(&self) -> bool {
        self.kind == "command" && !self.is_open()
    }

    /// A new terminal that asks the person about a command they declined.
    pub fn ask_again(&self, id: &str, command: Option<&str>, at: &str) -> Result<Terminal, ErrorObject> {
        if self.state != "declined" {
            return Err(self.wrong_state());
        }
        let mut again = Terminal::new(id, &self.kind, "awaitingUser", self.size, at);
        again.runs(command.or(self.command.as_deref()));
        Ok(again)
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
        let texts = [
            ("command", &self.command),
            ("startedAt", &self.started_at),
            ("endedAt", &self.ended_at),
        ];
        for (name, text) in texts {
            if let Some(text) = text {
                view[name] = text.as_str().into();
            }
        }
        if self.kind == "shell" && self.is_open() {
            // The fake's shells run nothing, but a command that one was opened for.
            view["idle"] = self.command.is_none().into();
        }
        if !self.agent_inputs.is_empty() {
            view["agentInputs"] = self.agent_inputs.len().into();
        }
        for (name, set) in [("background", self.background), ("shared", self.shared)] {
            if set {
                view[name] = true.into();
            }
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

    pub fn end(&mut self, state: &str, code: Option<i32>, at: &str) {
        self.state = state.to_owned();
        self.exit_code = code;
        if self.started_at.is_some() {
            self.ended_at = Some(at.to_owned());
        }
    }

    /// The server keeps nothing of what it printed so far.
    fn forget(&mut self) {
        self.dropped = self.head();
        self.kept.clear();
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

    pub fn change(&mut self, change: &TerminalChange, at: &str) -> Result<(), ErrorObject> {
        let command = self.kind == "command";
        let (waits, runs) = (
            command && self.state == "awaitingUser",
            command && self.state == "running",
        );
        match change {
            TerminalChange::Rename { title } => self.title = title.clone(),
            TerminalChange::Run {
                command,
                expected,
                private,
            } if waits && (expected.is_none() || *expected == self.command) => {
                self.state = "running".into();
                self.started_at = Some(at.to_owned());
                self.private = *private;
                self.runs(command.as_deref());
            }
            TerminalChange::Decline if waits => self.end("declined", None, at),
            TerminalChange::Stop if runs => self.end("interrupted", None, at),
            TerminalChange::Take if runs => self.driver = "person",
            TerminalChange::Return if runs && !self.private => self.driver = "agent",
            TerminalChange::Hide if runs => {
                self.private = true;
                self.shared = false;
                self.driver = "person";
                self.forget();
            }
            TerminalChange::Share { result } if command && self.private => {
                self.shared = result.is_some();
                if result.is_none() {
                    self.private = false;
                    self.forget();
                }
            }
            TerminalChange::Background { on } if runs && self.command.is_some() => self.background = *on,
            TerminalChange::Restore if self.off_the_list => self.off_the_list = false,
            _ => return Err(self.wrong_state()),
        }
        Ok(())
    }
}
