//! Conformance scenarios: JSON scripts that every server and every client library must pass.
//!
//! A scenario sets up the fake engine's sessions, then runs steps. A step sends a frame, expects a frame (with
//! wildcards), expects a close, drops and reopens the connection, moves the fake clock, or makes the fake engine act.
//! The scenarios live in `conformance/` beside this crate. The fake server (`nexus-protocol-fake`) plays them all;
//! a real server plays the ones whose `needs` it can meet.
//!
//! Wildcards in an expected frame:
//!
//! - `"$any"` matches any value, and `"$absent"` matches a missing field;
//! - `"$string"`, `"$number"`, `"$time"` (an RFC 3339 time) and `"$object"` match by shape;
//! - `"$save:name"` matches any value and keeps it; `"$var:name"` stands for a kept value, in a sent or expected frame.
//!
//! An expected object matches when each of its fields matches: an app ignores fields it does not know. An expected
//! array matches an array of the same length, item by item.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::agents::AgentStatus;
use crate::machines::Machine;
use crate::rows::{Org, Project};
use crate::schedules::Schedule;
use crate::shared_memory::NotePlace;

/// One scenario file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    pub name: String,
    /// What the scenario proves, for a person.
    pub about: String,
    /// The spec's subjects it covers, such as `resume` or `lagged`.
    pub covers: Vec<String>,
    /// The fake-only powers it uses. A real server skips a scenario that needs one it lacks.
    #[serde(default)]
    pub needs: Vec<Need>,
    /// The fake engine's state before the first step.
    #[serde(default)]
    pub setup: Setup,
    pub steps: Vec<Step>,
}

/// A power that only a fake server has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Need {
    /// `advance`: move the server's clock.
    Clock,
    /// `emit`, `emitDelta`: make the engine act, such as store an event or stream text. An `emit` with `runs` makes the
    /// session's agent run an app action, and one with `request` makes it ask the person for something.
    Engine,
    /// `pause`, `resume`: hold the app's reading, so the server's queue fills.
    Backpressure,
    /// `setup.limits`: small limits, so a short scenario reaches them.
    Limits,
    /// A session's `workspace` in the setup: a folder with these files.
    Workspace,
    /// A session's `terminals` in the setup, and an `emit` with `print` or `exit`. What is written to a terminal
    /// comes back as its output, and nothing else does.
    Terminals,
    /// `setup.start`: the settings and the limits that new sessions follow.
    Start,
    /// A session's `tools` in the setup, and an `emit` with `ui`: a tool that waits for an app.
    Tools,
    /// `$var:appToken`: the token of a third-party app the owner allowed, with every scope.
    ThirdParty,
    /// `$var:guestToken`: the token of a person each session is shared with. `$var:token` is the owner's.
    Guest,
    /// `setup.connectsOut`: the server is an engine that opened this connection itself, and the scenario is Gateway.
    ConnectsOut,
    /// Gateway's side of a person's computer: a session whose `where` has `online`, and an `emit` with `computer`.
    Computer,
    /// The server is the engine of a person's computer: an app signs it in, and adds its folders as projects.
    /// `$var:folder` is a folder on it.
    OwnComputer,
}

/// The fake server's state at the start.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    /// The token the server accepts. Absent: any token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// When the token ends, in milliseconds from the start of the clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_expires_ms: Option<u64>,
    /// The server's queue per connection, in messages. Absent: the server's own size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<u32>,
    /// Limits in place of the server's own, by their name in the hello.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub limits: Map<String, Value>,
    #[serde(default)]
    pub sessions: Vec<SetupSession>,
    /// The person's organizations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orgs: Vec<Org>,
    /// The projects the person can see.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
    /// The folders of some of `projects`, by project id, for a fake: a real engine has the person's own folders.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub project_folders: BTreeMap<String, SetupWorkspace>,
    /// The person's cloud machines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<Machine>,
    /// The schedules of the engine's computer, for a fake: a real engine makes its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedules: Vec<SetupSchedule>,
    /// The agents of the server.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<AgentStatus>,
    /// The notes that agents saved on the person's computer, oldest first. Absent: shared memory was never on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<SetupNote>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<SetupStart>,
    /// The server is a computer's engine, with remote control on, and it opened the connection itself. The scenario is
    /// Gateway. `token` stays the one that apps on the computer use.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub connects_out: bool,
}

/// A schedule and its prompt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupSchedule {
    pub schedule: Schedule,
    pub prompt: String,
}

/// A note that Claude Code saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupNote {
    pub text: String,
    pub place: NotePlace,
}

/// What new sessions follow. A start's field comes from the intent, then the project, then the person. Fields have
/// their names from the intent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStart {
    /// Each project's settings, by its id.
    #[serde(default)]
    pub projects: BTreeMap<String, Map<String, Value>>,
    /// The person's settings.
    #[serde(default)]
    pub person: Map<String, Value>,
    /// The values there are for a field. `model` has a list for each agent, by the agent's id.
    #[serde(default)]
    pub choices: Map<String, Value>,
    #[serde(default)]
    pub more_bases: bool,
    /// The values the organization allows, for the fields it limits.
    #[serde(default)]
    pub policy: BTreeMap<String, Vec<Value>>,
    /// The values the person allows a third-party app, for the fields they limit.
    #[serde(default)]
    pub app: BTreeMap<String, Vec<Value>>,
}

/// A session the fake engine holds, with its stored events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupSession {
    /// A session row (`rows::SessionRow`).
    pub row: Value,
    /// Event contents, stored with `seq` from 1 in this order.
    #[serde(default)]
    pub events: Vec<Value>,
    /// The session's folder. Absent: an empty folder with a git repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<SetupWorkspace>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terminals: Vec<SetupTerminal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<SetupTool>,
    /// Remote control does not include it, such as one from before the switch: it stays on its computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_included: bool,
    /// The message it starts with. A server tells it until the session has an event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message: Option<Value>,
}

/// A tool the session's agent has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupTool {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The app features it needs.
    #[serde(default)]
    pub requires: Vec<String>,
}

/// A session's folder. With a repository, it is on branch `main`, with one commit and no upstream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupWorkspace {
    /// The folder has a git repository.
    #[serde(default = "yes")]
    pub repository: bool,
    /// The folders right inside that have a repository of their own, each like the folder's. Only with no `repository`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<String>,
    /// The `origin` of a repository, as GitHub's `owner/name`: the folder's own by the empty path, or one of
    /// `repositories` by its name. Absent: the repository has no `origin`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub origins: BTreeMap<String, String>,
    /// By path.
    #[serde(default)]
    pub files: BTreeMap<String, SetupFile>,
    /// Symbolic links: each path and its target, as the link holds it.
    #[serde(default)]
    pub links: BTreeMap<String, String>,
    /// Text files outside the folder, by their path from it, such as `../report.md`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outside: BTreeMap<String, String>,
}

impl Default for SetupWorkspace {
    fn default() -> Self {
        SetupWorkspace {
            repository: true,
            repositories: Vec::new(),
            origins: BTreeMap::new(),
            files: BTreeMap::new(),
            links: BTreeMap::new(),
            outside: BTreeMap::new(),
        }
    }
}

fn yes() -> bool {
    true
}

/// One file of a session's folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetupFile {
    /// What it holds now. Absent with no `base64`: the file was deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The same, for a file that is not text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base64: Option<String>,
    /// What the last commit holds, for a tracked file that changed since. Absent: the same as now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    #[serde(default)]
    pub git: FileGit,
}

/// How git sees a file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileGit {
    #[default]
    Tracked,
    /// New, and git does not ignore it.
    Untracked,
    Ignored,
}

/// A terminal the session has at the start. It runs, at 80 by 24.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupTerminal {
    pub id: String,
    /// `shell` or `command`.
    pub kind: String,
    /// The whole command, of a shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Its `state`, when it is not `running`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// What it wrote so far.
    #[serde(default)]
    pub output: String,
    /// What the agent typed in it so far.
    #[serde(default, rename = "agentInputs", skip_serializing_if = "Vec::is_empty")]
    pub agent_inputs: Vec<String>,
}

/// One step. Each runs on the current connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// The app sends this frame.
    Send(Value),
    /// The next frame the app reads matches this one.
    Expect(Value),
    /// The server closes the connection with this code. Frames before the close are skipped.
    ExpectClose(u16),
    /// The app has nothing to read now.
    ExpectQuiet,
    /// The app closes its connection and opens a new one.
    Reconnect,
    /// The server's clock moves this many milliseconds.
    Advance(u64),
    /// The engine acts in a session. `{session, event, turn?}` stores an event. `{session, file: {path, text}}` writes
    /// a file as an agent does, or deletes it when `text` is null. `{session, print: {terminal, text}}` is output (or
    /// `base64`), and `{session, exit: {terminal, exitCode}}` ends a terminal. `{session, ui: {id, feature, command,
    /// args, summary, waitMs}}` is a tool that asks an app, and waits that long. `{computer: {machine, online}}`
    /// connects or drops a person's computer, and `{computer: {machine, off: true}}` turns its remote control off.
    /// `{note: {text, was?}}` is an agent that saves a note for every project, or puts `text` in the one that has `was`.
    Emit(Value),
    /// The engine streams text: `{session, delta}`.
    EmitDelta(Value),
    /// The app stops reading. The server's queue fills.
    Pause,
    /// The app reads again.
    Resume,
}

/// The values a scenario kept with `$save:`.
pub type Vars = BTreeMap<String, Value>;

/// `frame` with each `"$var:name"` replaced by its kept value. An unknown name stays as it is.
pub fn substitute(frame: &Value, vars: &Vars) -> Value {
    match frame {
        Value::String(text) => text
            .strip_prefix("$var:")
            .and_then(|name| vars.get(name))
            .cloned()
            .unwrap_or_else(|| frame.clone()),
        Value::Array(items) => Value::Array(items.iter().map(|item| substitute(item, vars)).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), substitute(value, vars)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether `actual` matches `expected`, keeping each `$save:` value. On a mismatch, says where.
pub fn matches(expected: &Value, actual: &Value, vars: &mut Vars) -> Result<(), String> {
    matches_at(expected, Some(actual), vars, "$")
}

fn matches_at(expected: &Value, actual: Option<&Value>, vars: &mut Vars, at: &str) -> Result<(), String> {
    if let Value::String(pattern) = expected
        && let Some(result) = wildcard(pattern, actual, vars)
    {
        return result.map_err(|want| format!("{at}: expected {want}, got {}", show(actual)));
    }
    let Some(actual) = actual else {
        return Err(format!("{at}: expected {expected}, got nothing"));
    };
    match (expected, actual) {
        (Value::Object(want), Value::Object(got)) => {
            for (key, value) in want {
                matches_at(value, got.get(key), vars, &format!("{at}.{key}"))?;
            }
            Ok(())
        }
        (Value::Array(want), Value::Array(got)) => {
            if want.len() != got.len() {
                return Err(format!("{at}: expected {} items, got {}", want.len(), got.len()));
            }
            for (index, (value, item)) in want.iter().zip(got).enumerate() {
                matches_at(value, Some(item), vars, &format!("{at}[{index}]"))?;
            }
            Ok(())
        }
        (want, got) if numbers_equal(want, got) || want == got => Ok(()),
        (want, got) => Err(format!("{at}: expected {want}, got {got}")),
    }
}

/// The result of a wildcard, or `None` when `pattern` is a plain string.
fn wildcard(pattern: &str, actual: Option<&Value>, vars: &mut Vars) -> Option<Result<(), &'static str>> {
    if let Some(name) = pattern.strip_prefix("$save:") {
        return Some(match actual {
            Some(value) => {
                vars.insert(name.to_owned(), value.clone());
                Ok(())
            }
            None => Err("a value to keep"),
        });
    }
    if let Some(name) = pattern.strip_prefix("$var:") {
        let kept = vars.get(name)?;
        return Some(if actual == Some(kept) {
            Ok(())
        } else {
            Err("the kept value")
        });
    }
    let ok = match pattern {
        "$any" => actual.is_some(),
        "$absent" => actual.is_none_or(Value::is_null),
        "$string" => actual.is_some_and(Value::is_string),
        "$number" => actual.is_some_and(Value::is_number),
        "$object" => actual.is_some_and(Value::is_object),
        "$time" => actual.and_then(Value::as_str).is_some_and(is_rfc3339),
        _ => return None,
    };
    Some(if ok { Ok(()) } else { Err(shape(pattern)) })
}

fn shape(pattern: &str) -> &'static str {
    match pattern {
        "$any" => "a value",
        "$absent" => "no value",
        "$string" => "a string",
        "$number" => "a number",
        "$object" => "an object",
        _ => "an RFC 3339 time",
    }
}

fn numbers_equal(want: &Value, got: &Value) -> bool {
    match (want.as_f64(), got.as_f64()) {
        (Some(want), Some(got)) => want == got,
        _ => false,
    }
}

fn show(value: Option<&Value>) -> String {
    value.map_or_else(|| "nothing".to_owned(), Value::to_string)
}

/// A loose RFC 3339 check: `YYYY-MM-DDTHH:MM:SS`, optional fraction, then `Z` or an offset.
pub fn is_rfc3339(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits =
        |range: std::ops::Range<usize>| bytes.get(range).is_some_and(|part| part.iter().all(u8::is_ascii_digit));
    let fixed = bytes.len() >= 20
        && digits(0..4)
        && bytes[4] == b'-'
        && digits(5..7)
        && bytes[7] == b'-'
        && digits(8..10)
        && matches!(bytes[10], b'T' | b't')
        && digits(11..13)
        && bytes[13] == b':'
        && digits(14..16)
        && bytes[16] == b':'
        && digits(17..19);
    if !fixed {
        return false;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let end = fraction.find(|c: char| !c.is_ascii_digit()).unwrap_or(fraction.len());
        if end == 0 {
            return false;
        }
        rest = &fraction[end..];
    }
    matches!(rest, "Z" | "z") || (rest.len() == 6 && matches!(&rest[..1], "+" | "-") && &rest[3..4] == ":")
}

/// What a connection gave the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Received {
    Frame(Value),
    /// The server closed the connection with this code.
    Closed(u16),
    /// Nothing to read now.
    Quiet,
}

/// A server a scenario runs against, driven one step at a time. The fake server implements it directly; a real
/// server's harness implements it over a socket.
pub trait Target {
    /// Values a scenario can name with `$var:`, such as a real server's `token`. The fake needs none.
    fn vars(&self) -> Vars {
        Vars::new()
    }
    /// Sets up the fake engine. A real server ignores the parts it cannot set.
    fn setup(&mut self, setup: &Setup);
    /// Opens a new connection, closing the current one first.
    fn connect(&mut self);
    fn send(&mut self, frame: Value);
    /// The next thing the app reads. A server that is still working may wait for it.
    fn receive(&mut self) -> Received;
    fn advance(&mut self, ms: u64);
    fn emit(&mut self, emit: &Value);
    fn emit_delta(&mut self, delta: &Value);
    fn pause(&mut self);
    fn resume(&mut self);
}

/// Plays a scenario against a target. Fails at the first step that does not match, naming it.
pub fn run(scenario: &Scenario, target: &mut impl Target) -> Result<(), String> {
    // A target that answers at once never waits, so one poll plays it all.
    let mut target = AtOnce(target);
    match pin!(play(scenario, &mut target)).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => Err(format!("{}: the target waited", scenario.name)),
    }
}

/// A [`Target`] that has to wait: a server over a socket, or a client library in front of one.
#[expect(
    async_fn_in_trait,
    reason = "one test plays one scenario on its own thread, so nothing needs these futures to be Send"
)]
pub trait AsyncTarget {
    /// See [`Target::vars`].
    fn vars(&self) -> Vars {
        Vars::new()
    }
    async fn setup(&mut self, setup: &Setup);
    async fn connect(&mut self);
    async fn send(&mut self, frame: Value);
    async fn receive(&mut self) -> Received;
    async fn advance(&mut self, ms: u64);
    async fn emit(&mut self, emit: &Value);
    async fn emit_delta(&mut self, delta: &Value);
    async fn pause(&mut self);
    async fn resume(&mut self);
}

struct AtOnce<'a, T>(&'a mut T);

impl<T: Target> AsyncTarget for AtOnce<'_, T> {
    fn vars(&self) -> Vars {
        self.0.vars()
    }
    async fn setup(&mut self, setup: &Setup) {
        self.0.setup(setup);
    }
    async fn connect(&mut self) {
        self.0.connect();
    }
    async fn send(&mut self, frame: Value) {
        self.0.send(frame);
    }
    async fn receive(&mut self) -> Received {
        self.0.receive()
    }
    async fn advance(&mut self, ms: u64) {
        self.0.advance(ms);
    }
    async fn emit(&mut self, emit: &Value) {
        self.0.emit(emit);
    }
    async fn emit_delta(&mut self, delta: &Value) {
        self.0.emit_delta(delta);
    }
    async fn pause(&mut self) {
        self.0.pause();
    }
    async fn resume(&mut self) {
        self.0.resume();
    }
}

/// Plays a scenario against a target that waits. The same steps as [`run`].
pub async fn play(scenario: &Scenario, target: &mut impl AsyncTarget) -> Result<(), String> {
    let mut vars = target.vars();
    target.setup(&scenario.setup).await;
    target.connect().await;
    for (index, step) in scenario.steps.iter().enumerate() {
        let fail = |message: String| format!("{} step {}: {message}", scenario.name, index + 1);
        match step {
            Step::Send(frame) => target.send(substitute(frame, &vars)).await,
            Step::Expect(expected) => match target.receive().await {
                Received::Frame(frame) => {
                    // A refusal says why, which the place of the mismatch does not.
                    let refused = frame.get("error").map(|error| format!(". The server said {error}"));
                    matches(&substitute(expected, &vars), &frame, &mut vars)
                        .map_err(|at| fail(at + &refused.unwrap_or_default()))?;
                }
                other => return Err(fail(format!("expected {expected}, got {other:?}"))),
            },
            Step::ExpectClose(code) => loop {
                match target.receive().await {
                    Received::Closed(got) if got == *code => break,
                    Received::Closed(got) => return Err(fail(format!("expected close {code}, got close {got}"))),
                    Received::Quiet => return Err(fail(format!("expected close {code}, got nothing"))),
                    Received::Frame(_) => {}
                }
            },
            Step::ExpectQuiet => match target.receive().await {
                Received::Quiet => {}
                other => return Err(fail(format!("expected nothing, got {other:?}"))),
            },
            Step::Reconnect => target.connect().await,
            Step::Advance(ms) => target.advance(*ms).await,
            Step::Emit(emit) => target.emit(&substitute(emit, &vars)).await,
            Step::EmitDelta(delta) => target.emit_delta(&substitute(delta, &vars)).await,
            Step::Pause => target.pause().await,
            Step::Resume => target.resume().await,
        }
    }
    Ok(())
}

/// Lists each scenario file with its text, in the crate.
macro_rules! bundle {
    ($($name:literal),* $(,)?) => {
        &[$((concat!($name, ".json"), include_str!(concat!("../conformance/", $name, ".json")))),*]
    };
}

/// Every scenario file's name and text. A test compares it with the folder.
const BUNDLED: &[(&str, &str)] = bundle![
    "01-hello",
    "02-version-unsupported",
    "03-token-refused",
    "04-hello-timeout",
    "05-errors",
    "06-rows",
    "07-resume",
    "08-seq-ahead",
    "09-live-events",
    "10-deltas",
    "11-lagged",
    "12-idempotency",
    "13-prompts",
    "14-turns",
    "15-token-expiry",
    "16-subscription-ended",
    "17-commands-order",
    "18-acted-at",
    "19-attention-at",
    "20-listing",
    "21-agent-settings",
    "22-rest-facts",
    "23-continue-after-limit",
    "24-fast-mode",
    "25-session-name",
    "26-session-list",
    "27-queue",
    "28-interrupt",
    "29-queue-words",
    "30-stop-holds-queue",
    "31-question-answers",
    "32-account",
    "33-chat-settings",
    "34-session-lifecycle",
    "35-queue-attachments",
    "36-side-chat",
    "37-subsession",
    "38-session-card",
    "39-session-request",
    "40-session-details",
    "41-agent-work",
    "42-agent-work-owner-only",
    "43-nested-sessions",
    "44-pull-request",
    "45-pull-request-owner-only",
    "46-pull-request-third-party",
    "47-pull-request-watch",
    "48-agent-asks",
    "49-start-request",
    "50-machines",
    "51-agents",
    "52-agent-accounts",
    "53-agent-installs",
    "58-last-turn",
    "59-fork",
    "60-merge-back",
    "61-merge-back-owner-only",
    "62-merge-back-third-party",
    "63-rewind-with-files",
    "64-rewind-with-files-owner-only",
    "66-steer",
    "67-queue-held-by",
    "68-pull-request-watch-owner-only",
    "69-pull-request-watch-third-party",
    "computer/01-connects-out",
    "computer/02-offline",
    "computer/03-waiting-message",
    "computer/04-switched-off",
    "computer/05-owner-only",
    "engine/01-sign-in",
    "engine/02-add-project",
    "engine/03-project-commands",
    "engine/04-project-settings",
    "engine/05-list-folders",
    "engine/06-watch-projects",
    "engine/07-clone-project",
    "engine/08-engine-settings",
    "engine/09-schedules",
    "engine/10-mcp-servers",
    "engine/11-shared-memory",
    "engine/12-custom-agents",
    "engine/13-notes-for-cloud",
    "engine/14-keep-sign-in",
    "engine/15-engine-update",
    "engine/16-own-worktrees",
    "engine/17-cloud-projects",
    "engine/18-cloud-clone",
    "start/01-resolve",
    "start/02-refused",
    "start/03-narrowed",
    "start/04-create",
    "start/05-no-project",
    "start/06-plan-account",
    "start/07-cancel-start",
    "start/08-cancel-start-owner-only",
    "start/09-notes",
    "start/10-first-message",
    "terminals/01-shell",
    "terminals/02-resume",
    "terminals/03-kept-bytes",
    "terminals/04-lagged",
    "terminals/05-exit",
    "terminals/06-shared-command",
    "terminals/07-share-a-result",
    "terminals/08-one-command",
    "terminals/09-ask-again",
    "terminals/10-agent-inputs",
    "terminals/11-history-pages",
    "terminals/12-list",
    "terminals/13-idle",
    "tools/01-list",
    "tools/02-ui-prompt",
    "tools/03-ui-ends",
    "tools/04-ui-who-answers",
    "tools/05-browser-request",
    "tools/06-video-request",
    "turns/01-pages",
    "turns/02-wait",
    "workspace/01-files",
    "workspace/02-paths",
    "workspace/03-read-ranges",
    "workspace/04-write",
    "workspace/05-changes",
    "workspace/06-watch-changes",
    "workspace/07-git",
    "workspace/08-order",
    "workspace/09-shared-repository",
    "workspace/10-shared-no-repository",
    "workspace/11-owner-only",
    "workspace/12-every-file",
    "workspace/13-search-marks",
    "workspace/14-whole-patch",
    "workspace/15-one-commit",
    "workspace/16-repositories",
    "workspace/17-push",
    "workspace/18-outputs",
    "workspace/19-shared-extras",
    "workspace/20-write-upload",
    "workspace/21-pull-requests",
    "workspace/22-extras-owner-only",
    "workspace/23-git-init",
    "workspace/24-git-identity",
    "workspace/25-commit-files",
    "workspace/26-watch-git",
    "workspace/27-delete-file",
    "workspace/28-delete-file-owner-only",
    "workspace/29-project-files",
    "workspace/30-project-files-owner-only",
];

/// Every scenario, from the crate itself. For a server in another repository, whose tests have no checkout of this one.
pub fn bundled() -> Result<Vec<Scenario>, String> {
    BUNDLED
        .iter()
        .map(|(name, text)| serde_json::from_str(text).map_err(|error| format!("{name}: {error}")))
        .collect()
}

/// Reads every scenario in a folder and its subfolders, sorted by path.
pub fn load_dir(dir: &std::path::Path) -> Result<Vec<Scenario>, String> {
    let mut paths = Vec::new();
    collect(dir, &mut paths)?;
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
        })
        .collect()
}

fn collect(dir: &std::path::Path, paths: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for path in entries.filter_map(|entry| entry.ok().map(|entry| entry.path())) {
        if path.is_dir() {
            collect(&path, paths)?;
        } else if path.extension().is_some_and(|ext| ext == "json") {
            paths.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_frame_matches_only_what_the_scenario_names() {
        let mut vars = Vars::new();
        let frame = json!({"id": 1, "ok": {"sub": 7, "head": 3, "extra": true}});
        matches(
            &json!({"id": 1, "ok": {"sub": "$save:sub", "head": 3}}),
            &frame,
            &mut vars,
        )
        .expect("a subset matches");
        assert_eq!(vars["sub"], json!(7));
        let wrong = [
            json!({"ok": {"sub": "$var:sub", "head": 4}}),
            json!({"ok": {"extra": "$absent"}}),
            json!({"ok": {"missing": "$any"}}),
            json!({"ok": {"head": "$string"}}),
            json!({"ok": "$time"}),
        ];
        for expected in wrong {
            assert!(
                matches(&expected, &frame, &mut vars).is_err(),
                "{expected} matched {frame}"
            );
        }
        assert!(matches(&json!([1]), &json!([1, 2]), &mut vars).is_err());
    }

    #[test]
    fn the_crate_bundles_the_whole_folder() {
        let folder = load_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance")).expect("folder");
        assert_eq!(bundled().expect("bundled"), folder, "add the new file to BUNDLED");
    }

    #[test]
    fn rfc3339_needs_a_zone() {
        assert!(is_rfc3339("2026-12-21T07:00:00.123Z"));
        assert!(is_rfc3339("2026-12-21T07:00:00+01:00"));
        assert!(!is_rfc3339("2026-12-21T07:00:00"));
        assert!(!is_rfc3339("2026-12-21 07:00:00Z"));
    }
}
