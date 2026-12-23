//! Notices the workbench writes for the agent, read back from a session's log so a screen can draw them as steps. A log
//! keeps only the text, so the words the writers and the readers share are here.

/// What the notice says between who started the commands and their names.
pub const STILL_RUNNING: &str = " still running after your turn ended: ";
/// What ends the notice, after which commands to stop.
pub const STOP_OR_TELL: &str = " with terminal_stop. Keep one running only when the person needs it, such as a server they \
     asked for, and tell them.";

/// The notice of commands left running, read back from the transcript's `Notice` row, so the app can draw it as steps
/// and not as the sentence the agent reads. History keeps only the text, so the app reads it here, beside the function
/// that writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverNotice {
    /// The commands the notice names, at least one.
    pub commands: Vec<LeftoverCommand>,
    /// How many more it only counts.
    pub more: usize,
}

impl LeftoverNotice {
    /// The first command's id. Each command is named at most once, so it tells one notice from another.
    pub fn key(&self) -> &str {
        self.commands.first().map_or("", |command| command.id.as_str())
    }
}

/// One command of a [`LeftoverNotice`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverCommand {
    /// The command's execution id.
    pub id: String,
    /// The name the agent saw, cleaned by `notice_name`; empty when it had none.
    pub name: String,
    /// The sub-agent that started it; empty when the notice does not name it.
    pub subagent: Option<String>,
}

/// Reads a notice written by `format_notice`; None for any other text.
pub fn leftover_notice(text: &str) -> Option<LeftoverNotice> {
    let (who, rest) = text.trim().split_once(STILL_RUNNING)?;
    if !matches!(
        who,
        "This command you started is" | "These commands you started are" | "This command is" | "These commands are"
    ) {
        return None;
    }
    let (mut rest, _) = rest.strip_suffix(STOP_OR_TELL)?.rsplit_once(". Stop ")?;
    let mut notice = LeftoverNotice {
        commands: Vec::new(),
        more: 0,
    };
    loop {
        if let Some(more) = rest.strip_suffix(" more").and_then(|count| count.parse().ok()) {
            notice.more = more;
            break;
        }
        let (name, id, after) = named_command(rest)?;
        let (subagent, after) = if let Some(quoted) = after.strip_prefix(", started by sub-agent \"") {
            let (title, after) = quoted.split_once('"')?;
            (Some(title.to_string()), after)
        } else if let Some(after) = after.strip_prefix(", started by a sub-agent") {
            (Some(String::new()), after)
        } else {
            (None, after)
        };
        notice.commands.push(LeftoverCommand {
            id: id.to_string(),
            name: name.to_string(),
            subagent,
        });
        if after.is_empty() {
            break;
        }
        rest = after.strip_prefix(", ")?;
    }
    (!notice.commands.is_empty()).then_some(notice)
}

/// What the notice says between the command and its minutes.
pub const SILENT_FOR: &str = " has printed nothing for ";
/// What ends the notice, after its minutes.
pub const MAY_BE_HUNG: &str = " min; it may be hung. Check it with terminal_read, or stop it with terminal_stop.";

/// What follows the notice in the row for one the agent could not take.
pub const NOT_TOLD: &str = " The agent was not told: ";

/// A silent watched command's notice, read back from the transcript's `Notice` row, as [`crate::event::WatchNotice`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SilentNotice {
    /// The command's execution id.
    pub id: String,
    /// The name the agent saw; empty when it had none.
    pub name: String,
    /// How long it had printed nothing.
    pub minutes: u64,
    /// False for the row that says the agent was not told.
    pub delivered: bool,
}

/// Reads a notice written by `silence_notice`, or its row when the agent was not told; None for any other text.
pub fn silent_notice(text: &str) -> Option<SilentNotice> {
    let (name, id, after) = named_command(text.trim().strip_prefix("The watched command ")?)?;
    let (minutes, end) = after.strip_prefix(SILENT_FOR)?.split_once(MAY_BE_HUNG)?;
    if !end.is_empty() && !end.starts_with(NOT_TOLD) {
        return None;
    }
    Some(SilentNotice {
        id: id.to_string(),
        name: name.to_string(),
        minutes: minutes.parse().ok()?,
        delivered: end.is_empty(),
    })
}

/// Reads a command as the notices write one, `"name" (id)` or its bare id: its name, its id, and the text after it. A
/// name never holds a double quote (`notice_name`), so the first one after it closes it.
fn named_command(text: &str) -> Option<(&str, &str, &str)> {
    let (name, id, after) = match text.strip_prefix('"') {
        Some(quoted) => {
            let (name, rest) = quoted.split_once("\" (")?;
            let (id, after) = rest.split_once(')')?;
            (name, id, after)
        }
        None => {
            let end = text.find([',', ' ']).unwrap_or(text.len());
            ("", &text[..end], &text[end..])
        }
    };
    (!id.is_empty() && !id.contains(char::is_whitespace)).then_some((name, id, after))
}

/// How a notice starts that says an agent leaves a project's own settings off, because nobody trusted the project yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsOff {
    /// The agent's name in its notices.
    pub agent: &'static str,
    pub start: &'static str,
}

pub const CLAUDE_OFF: SettingsOff = SettingsOff {
    agent: "Claude",
    start: "This project's own Claude settings are off",
};
pub const OPENCODE_OFF: SettingsOff = SettingsOff {
    agent: "OpenCode",
    start: "This project's own OpenCode config is off",
};
#[cfg(feature = "muse")]
pub const MUSE_OFF: SettingsOff = SettingsOff {
    agent: "Muse Code",
    start: "This project's own Muse Code config is off",
};

/// The notice a session gets in a project nobody answered yet, read back so a window can offer the answer beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustNotice {
    /// The agent the notice is about: "Claude" or "OpenCode".
    pub agent: &'static str,
    /// What the project's settings would turn on, as `Found::summary` wrote it: "3 skills, subagents or slash
    /// commands".
    pub found: String,
}

/// The notice `text` when it is the one for a project nobody answered yet (`limited`); None for any other notice,
/// a review's or a changed worktree's included: trusting the project does not change those.
pub fn trust_notice(text: &str) -> Option<TrustNotice> {
    [
        CLAUDE_OFF,
        OPENCODE_OFF,
        #[cfg(feature = "muse")]
        MUSE_OFF,
    ]
    .into_iter()
    .find_map(|off| {
        let rest = text.strip_prefix(off.start)?.strip_prefix(" (")?;
        let (found, _) = rest.split_once("). ")?;
        Some(TrustNotice {
            agent: off.agent,
            found: found.to_string(),
        })
    })
}
