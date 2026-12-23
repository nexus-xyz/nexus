//! Voice answers a card (an approval, a question) in a Code session, behind Settings' "Answer cards by voice", off
//! by default. Rules with no GPUI: how risky a card is, how it is read back, and which words answer it.
//!
//! - A low-risk approval ([`Tier::Voice`]) takes a clear spoken verb: "approve" or "deny" and their plain variants.
//!   Anything else is asked again once, then left for the screen.
//! - Any other approval ([`Tier::Confirm`]) may be denied by voice. Approving it needs Touch ID as well: voice alone
//!   never approves it. Merges, deploys, deletes, payments, credentials and every tool this file cannot prove low-risk
//!   land here.
//! - Voice takes an answer to a command or an edit only after it said all of what runs ([`said`]): from the request,
//!   never from its one-line summary. One it cannot say whole waits for the screen, as does one that asks for a full
//!   review.
//! - A plan, a private question or several questions ([`Tier::Screen`]) are only read back: they wait for the screen.
//! - One open question ([`Tier::Question`]) takes free speech as its answer.
//!
//! The call binds each answer to the card's request id (`call.rs`), and the app sends it with the person's own
//! session, through the path a click on the card takes (`session_voice_cards.rs` in the app).

use nexus_desktop_core::prompt_link::clean_prompt;
use nexus_desktop_transcript::permission_input::{directory, payload};
use nexus_workbench::event::ApprovalReview;
use nexus_workbench::tool_rows::{RequestFolder, request_folder};
use serde_json::Value;

use super::spoken::{clip, sentence};

/// A card waiting in the session, as voice needs it: the request it answers, the tool, its one-line summary, and
/// what the tool is given (a command, a file, a question), and how much of it the person must read to allow it.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub request_id: String,
    pub tool: String,
    pub summary: String,
    pub input: Value,
    pub review: ApprovalReview,
}

/// How far voice may answer a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Approve or deny by voice.
    Voice,
    /// Deny by voice; approve only with Touch ID too.
    Confirm,
    /// Read back only: it waits for the screen.
    Screen,
    /// One open question, this one: free speech answers it.
    Question(String),
}

/// What a spoken turn says to an approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Approve,
    Deny,
    Unclear,
}

/// The answer the call sends for a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardAnswer {
    /// Approve it. `confirm`: Touch ID must agree first ([`Tier::Confirm`]).
    Allow {
        confirm: bool,
    },
    Deny,
    /// A question's answer, in the person's words.
    Text(String),
}

/// The tool whose approval carries the agent's questions (the app's `code_dock::QUESTION_TOOL`).
const QUESTION_TOOL: &str = "AskUserQuestion";
/// The tool whose approval asks to leave plan mode with a plan (the app's `code_dock::PLAN_TOOL`).
const PLAN_TOOL: &str = "ExitPlanMode";

/// The most characters of a request that voice says.
const SAID_CHARS: usize = 120;

/// Tools that run a command.
const SHELLS: [&str; 2] = ["Bash", "exec_command"];
/// Tools that only read.
const READS: [&str; 6] = ["Read", "Glob", "Grep", "LS", "NotebookRead", "WebSearch"];
/// Tools that change a file in the session's folder.
const EDITS: [&str; 4] = ["Edit", "MultiEdit", "Write", "NotebookEdit"];
/// Shell commands known to read or test only, by their first words.
const SAFE_COMMANDS: [&[&str]; 22] = [
    &["ls"],
    &["pwd"],
    &["cat"],
    &["head"],
    &["tail"],
    &["wc"],
    &["grep"],
    &["rg"],
    &["git", "status"],
    &["git", "diff"],
    &["git", "log"],
    &["git", "show"],
    &["cargo", "test"],
    &["cargo", "check"],
    &["cargo", "clippy"],
    &["cargo", "build"],
    &["cargo", "nextest"],
    &["npm", "test"],
    &["pnpm", "test"],
    &["yarn", "test"],
    &["pytest"],
    &["go", "test"],
];
/// Characters that chain, redirect or substitute shell commands: a command with one is not proved safe.
const SHELL_CONTROL: [char; 9] = [';', '&', '|', '>', '<', '`', '$', '\n', '\\'];
/// Words that mark a card as risky wherever they show: merges, deploys, deletes, payments, credentials.
const RISKY: [&str; 28] = [
    "merge",
    "deploy",
    "delete",
    "rm",
    "rmdir",
    "push",
    "publish",
    "release",
    "pay",
    "payment",
    "payments",
    "charge",
    "invoice",
    "transfer",
    "password",
    "passwd",
    "credential",
    "credentials",
    "secret",
    "secrets",
    "token",
    "apikey",
    "api_key",
    "id_rsa",
    "id_ed25519",
    "keychain",
    "sudo",
    "drop",
];

/// Hidden files and folders that hold credentials.
const HIDDEN: [&str; 3] = [".env", ".ssh", ".aws"];

/// The questions in a question card's input.
fn questions(input: &Value) -> &[Value] {
    input
        .get("questions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// How far voice may answer `card`.
pub fn tier(card: &Card) -> Tier {
    if card.tool == PLAN_TOOL {
        return Tier::Screen;
    }
    if card.tool == QUESTION_TOOL {
        return match questions(&card.input) {
            [only] if only.get("isSecret").and_then(Value::as_bool) != Some(true) => {
                match only.get("question").and_then(Value::as_str) {
                    Some(question) if !question.trim().is_empty() => Tier::Question(question.trim().to_string()),
                    _ => Tier::Screen,
                }
            }
            _ => Tier::Screen,
        };
    }
    if card.review != ApprovalReview::Standard {
        return Tier::Screen;
    }
    if (SHELLS.contains(&card.tool.as_str()) || EDITS.contains(&card.tool.as_str())) && said(card).is_none() {
        return Tier::Screen;
    }
    if low_risk(card) { Tier::Voice } else { Tier::Confirm }
}

/// What a command or an edit does, as voice says it: the command with its folder, or the file. None when that is not
/// all of it (another field changes what runs, such as a sandbox turned off), when it is too long to say, or when a
/// character in it cannot be heard.
fn said(card: &Card) -> Option<String> {
    let tool = card.tool.as_str();
    if EDITS.contains(&tool) {
        return heard(edited(card)).map(str::to_string);
    }
    let command = payload(None, tool, &card.input);
    // `payload` answers with every field when the command alone is not the whole request.
    if !card
        .input
        .as_object()?
        .values()
        .any(|value| value.as_str() == Some(&command))
        || request_folder(&card.input) == RequestFolder::Uncertain
    {
        return None;
    }
    let command = heard(&command)?;
    match directory(&card.input) {
        Some(folder) => Some(format!("{command}, in {}", heard(folder)?)),
        None => Some(command.to_string()),
    }
}

/// The file an edit changes.
fn edited(card: &Card) -> &str {
    ["file_path", "notebook_path"]
        .iter()
        .find_map(|key| card.input.get(key).and_then(Value::as_str))
        .unwrap_or_default()
}

/// `text` when voice can say all of it: something, not too long, and no character that shows nothing.
fn heard(text: &str) -> Option<&str> {
    let text = text.trim();
    let (clean, hidden, _) = clean_prompt(text);
    (!text.is_empty() && !hidden && clean == text && text.chars().count() <= SAID_CHARS).then_some(text)
}

/// Whether `card` is proved low-risk: a read, an edit of an ordinary file, or a known safe command, with no risky word.
fn low_risk(card: &Card) -> bool {
    let text = |key: &str| card.input.get(key).and_then(Value::as_str).unwrap_or_default();
    if risky(&card.summary) {
        return false;
    }
    let tool = card.tool.as_str();
    if READS.contains(&tool) {
        return !risky(text("file_path")) && !risky(text("path")) && !risky(text("pattern"));
    }
    if EDITS.contains(&tool) {
        return !risky(edited(card));
    }
    if SHELLS.contains(&tool) {
        return safe_command(text("command"));
    }
    false
}

/// Whether `command` is one known safe command, alone.
fn safe_command(command: &str) -> bool {
    let command = command.trim();
    if command.is_empty() || command.contains(SHELL_CONTROL) || risky(command) {
        return false;
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    SAFE_COMMANDS.iter().any(|safe| words.starts_with(safe))
}

/// Whether `text` holds a risky word, or names a hidden credentials folder or file.
fn risky(text: &str) -> bool {
    let lower = text.to_lowercase();
    HIDDEN.iter().any(|part| lower.contains(part))
        || lower
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| RISKY.contains(&word))
}

/// Words that carry no answer around the verb: "yes, approve it, please".
const FILLER: [&str; 9] = ["yes", "yeah", "yep", "please", "it", "that", "this", "one", "nexus"];
const APPROVE: [&str; 4] = ["approve", "approved", "allow", "allowed"];
const DENY: [&str; 6] = ["deny", "denied", "reject", "decline", "no", "nope"];

/// The verb in a spoken answer to an approval: exactly one, with only filler words around it. "Yes" alone is not one.
pub fn verb(said: &str) -> Verb {
    let lower = said.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty() && !FILLER.contains(word))
        .collect();
    let approves = words.iter().filter(|word| APPROVE.contains(word)).count();
    let denies = words.iter().filter(|word| DENY.contains(word)).count();
    let others = words.len() - approves - denies;
    match (approves > 0, denies > 0, others) {
        (true, false, 0) => Verb::Approve,
        (false, true, 0) => Verb::Deny,
        _ => Verb::Unclear,
    }
}

/// What will run, for the read-back: a command as it is, another tool by its name and what it is given.
fn what(card: &Card) -> String {
    let what = said(card).unwrap_or_else(|| clip(card.summary.trim(), SAID_CHARS));
    if SHELLS.contains(&card.tool.as_str()) {
        return format!("run: {}", sentence(&what));
    }
    format!("use {}: {}", card.tool, sentence(&what))
}

/// The one sentence Nexus says for `card`: what will run or what is asked. It names no answer word: the microphone
/// may hear it back, and an echoed "deny" must not answer the card. The second ask names them ([`ASK_AGAIN`]).
pub fn read_back(card: &Card) -> String {
    match tier(card) {
        Tier::Voice => format!("The agent wants to {} Should it go ahead?", what(card)),
        Tier::Confirm => format!("The agent wants to {} It needs Touch ID to go ahead.", what(card)),
        Tier::Screen => {
            let summary = clip(card.summary.trim(), 120);
            format!(
                "The agent needs you in the session: {} Answer it on the screen.",
                sentence(&summary)
            )
        }
        Tier::Question(question) => format!("The agent asks: {}", clip(&question, 200)),
    }
}

/// The second ask, after an answer that was not clear. An answer heard within the echo's tail that repeats it is
/// dropped as echo, so the person may need to say it again.
pub const ASK_AGAIN: &str = "Say approve or deny.";
/// What Nexus says when it leaves the card for the screen.
pub const LEFT: &str = "I'll leave it on the screen.";
/// What Nexus says once an answer went out.
pub const APPROVED: &str = "Approved.";
pub const DENIED: &str = "Denied.";
pub const ANSWERED: &str = "Sent.";
/// What Nexus says while the system asks for Touch ID.
pub const CONFIRM: &str = "Confirm with Touch ID.";

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
