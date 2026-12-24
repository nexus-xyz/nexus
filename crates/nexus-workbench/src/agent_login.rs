//! Nexus runs the agent's own sign-in, so the person does not type a command: `claude auth login --claudeai` and
//! `codex login` (or `codex login --device-auth`), with the account's folder in the environment. The login opens the
//! browser itself. Nexus reads the sign-in link, Codex's one-time code and the last diagnostic from either pipe.
//! A JSON error can span lines. Unknown output is never fatal: the page waits for the login to end, or for the account
//! to read as signed in.
//!
//! Checked on 2026-11-17 against Claude Code 2.1.323 and codex-cli 0.169.0, with temporary folders, no terminal and
//! stdin closed. Claude's login keeps waiting for a pasted code after it prints its link; Codex's browser login serves
//! a callback on port 1455, and its device login prints a link and a code that expires in 15 minutes.
//!
//! A link is offered or opened only when it is https on a vendor's sign-in host ([`vetted`]). A pasted code goes to
//! the login's stdin once, and Nexus keeps no copy.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::accounts;
use crate::event::SessionAgent;
use crate::harness::harness;
use crate::plans::PlanUsage;
use crate::process::{self, Spawn};

mod diagnostic;
pub use diagnostic::sentence;

/// How long a sign-in may wait for the person.
pub const DEADLINE: Duration = Duration::from_secs(15 * 60);
/// How long to read what a login printed after it ended.
const DRAIN: Duration = Duration::from_millis(500);
/// What Codex's device code lasts when its line does not say.
const CODE_MINUTES: u64 = 15;

/// The hosts a sign-in link may point to, and their subdomains.
const HOSTS: [&str; 3] = ["claude.com", "claude.ai", "auth.openai.com"];

/// How the login reaches the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The login opens the browser, and the vendor calls it back.
    Browser,
    /// Codex prints a link and a one-time code to enter there.
    DeviceCode,
}

/// The sign-in of an agent whose accounts Nexus keeps.
#[derive(Clone, Copy)]
pub struct Way {
    /// The arguments of its login. A known email is filled in where the agent can.
    pub args: fn(email: Option<&str>, mode: Mode) -> Vec<String>,
    /// The arguments that sign its login out.
    pub sign_out: &'static [&'static str],
    /// Its login can take a device code in place of the browser's callback.
    pub device_code: bool,
    /// Its login takes a code pasted back from the browser.
    pub pastes_code: bool,
    /// A signed-in login with no plan tier has nothing to pay with.
    pub needs_tier: bool,
    /// It banks limit resets that a press can use.
    pub banks_resets: bool,
}

/// How `agent` signs in. None: Nexus has no sign-in to run for it.
pub fn way(agent: SessionAgent) -> Option<Way> {
    harness(agent).accounts().map(|folders| folders.sign_in)
}

/// What the login said or did.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The login started, in this mode. A Codex login that falls back to the device code starts again.
    Started(Mode),
    /// A vetted sign-in link.
    Link(String),
    /// Codex's one-time code, and when it expires.
    Code { code: String, expires_at: Instant },
    /// A short diagnostic from the login.
    Line(String),
    /// The login ended.
    Exited(Exit),
}

/// How the login ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Exit {
    /// Its exit code (None: killed by a signal).
    Status(Option<i32>),
    /// Cancelled, or the page closed.
    Cancelled,
    /// The deadline passed first.
    TimedOut,
    /// It could not start.
    NotStarted(String),
}

impl Exit {
    pub fn succeeded(&self) -> bool {
        *self == Exit::Status(Some(0))
    }
}

/// Why a login ended without signing in.
#[derive(Clone, Debug, PartialEq)]
pub enum Unsuccessful {
    Cancelled,
    TimedOut,
    /// With what it said last.
    Failed(Option<String>),
}

/// Both agents can report an interrupted login as an ordinary nonzero exit. `reason`: what the login said last.
pub fn unsuccessful(status: Option<i32>, reason: Option<String>) -> Unsuccessful {
    let text = reason.as_deref().unwrap_or_default().to_ascii_lowercase();
    if status == Some(130)
        || text.contains("cancelled")
        || text.contains("canceled")
        || text.contains("access_denied")
        || text.contains("user denied")
    {
        Unsuccessful::Cancelled
    } else if text.contains("timed out") || text.contains("timeout") {
        Unsuccessful::TimedOut
    } else {
        Unsuccessful::Failed(reason)
    }
}

/// One sign-in to run.
#[derive(Clone, Debug)]
pub struct Options {
    pub agent: SessionAgent,
    /// The agent's program.
    pub program: PathBuf,
    /// Arguments before the agent's own: a wrapper's (a test runs its fake through `/bin/sh`). Empty for the agent.
    pub program_args: Vec<String>,
    /// The environment, without what bills elsewhere (`plan_env`).
    pub env: HashMap<String, String>,
    /// The extra account's folder; None for the agent's own login.
    pub dir: Option<PathBuf>,
    pub cwd: PathBuf,
    /// Sign in again on a known email: Claude pre-fills it.
    pub email: Option<String>,
    pub mode: Mode,
    pub deadline: Duration,
}

/// Claude Code asks macOS to save a new login in the default keychain. If there is none,
/// starting OAuth can raise a system-wide reset prompt. A fresh lookup sees repairs on retry.
pub fn check_login_storage(agent: SessionAgent) -> Result<(), String> {
    if cfg!(target_os = "macos") && agent == SessionAgent::Claude {
        use std::process::Stdio;
        let status = process::command("/usr/bin/security")
            .args(["default-keychain", "-d", "user"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !status.is_ok_and(|status| status.success()) {
            return Err("This Mac can’t save a Claude sign-in right now.".into());
        }
    }
    Ok(())
}

/// The login's arguments.
pub fn args(agent: SessionAgent, email: Option<&str>, mode: Mode) -> Result<Vec<String>, String> {
    let way = way(agent).ok_or("Nexus cannot sign this agent in.")?;
    Ok((way.args)(email, mode))
}

/// What to start: the account's folder goes in the agent's variable; the agent's own login keeps its default.
pub fn command(options: &Options, mode: Mode) -> Result<Spawn, String> {
    let mut env = options.env.clone();
    if let Some(dir) = &options.dir {
        accounts::set_account_dir_env(&mut env, options.agent, dir);
    }
    let mut args = options.program_args.clone();
    args.extend(self::args(options.agent, options.email.as_deref(), mode)?);
    Ok(Spawn {
        program: options.program.clone(),
        args,
        env,
        cwd: options.cwd.clone(),
    })
}

// ---------------------------------------------------------------- signing out

/// How long a sign-out may take.
const SIGN_OUT: Duration = Duration::from_secs(10);

fn sign_out_command(way: Way, program: PathBuf, env: HashMap<String, String>, cwd: PathBuf) -> Spawn {
    Spawn {
        program,
        args: way.sign_out.iter().map(|arg| arg.to_string()).collect(),
        env,
        cwd,
    }
}

/// Signs the agent's own login out. Its folder stays. `env`: without what bills elsewhere.
pub async fn sign_out(
    agent: SessionAgent,
    program: PathBuf,
    env: HashMap<String, String>,
    cwd: PathBuf,
) -> Result<(), String> {
    let way = way(agent).ok_or("This agent has no sign-out command.")?;
    finish_sign_out(agent, &sign_out_command(way, program, env, cwd)).await
}

async fn finish_sign_out(agent: SessionAgent, logout: &Spawn) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + SIGN_OUT;
    let mut child = crate::agent_sandbox::spawn_probe(
        logout,
        agent,
        deadline.into_std(),
        crate::agent_sandbox::ProbeEnd::Immediate,
    )
    .await
    .map_err(|error| format!("Could not start sign-out: {error}"))?;
    let status = tokio::time::timeout_at(deadline, child.wait())
        .await
        .map_err(|_| "Sign-out timed out. Try again.".to_string())?
        .map_err(|error| format!("Could not finish sign-out: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("The agent could not sign out. Try again.".into())
    }
}

/// Signs an extra account out (its stored login goes too), then deletes its folder. A profile that the person linked
/// keeps its login and its folder: only the link goes. Blocks: call it off the async threads.
pub fn sign_out_and_remove(
    root: &Path,
    agent: SessionAgent,
    id: &str,
    program: Option<PathBuf>,
    mut env: HashMap<String, String>,
) -> Result<(), String> {
    use crate::agent_sandbox::{ProbeEnd, prepare_probe, spawn_prepared_probe};
    accounts::remove_with_sign_out(root, agent, id, |dir| {
        let (Some(program), Some(way)) = (program, way(agent)) else {
            return Ok(());
        };
        accounts::set_account_dir_env(&mut env, agent, dir);
        let logout = sign_out_command(way, program, env, dir.to_path_buf());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        runtime.block_on(async {
            let deadline = tokio::time::Instant::now() + SIGN_OUT;
            let logout = prepare_probe(&logout, agent, deadline.into_std(), ProbeEnd::Immediate)
                .await
                .map_err(|error| format!("Could not start sign-out: {error}"))?;
            // A sign-out process that fails or hangs does not keep the folder.
            match spawn_prepared_probe(&logout, deadline.into_std(), ProbeEnd::Immediate) {
                Ok(mut child) => {
                    if tokio::time::timeout_at(deadline, child.wait()).await.is_err() {
                        eprintln!("nexus-workbench: signing {id} out did not end; removing it anyway");
                    }
                }
                Err(error) => eprintln!("nexus-workbench: could not sign {id} out: {error}; removing it anyway"),
            }
            Ok(())
        })
    })
}

// ---------------------------------------------------------------- reading what the login prints

/// `text` without terminal escapes (colors, cursor moves, titles) and control characters. A carriage return keeps
/// what follows it, as a terminal would show it.
pub fn strip_ansi(text: &str) -> String {
    let text = text.trim_end_matches(['\r', '\n']);
    let text = text.rsplit('\r').find(|part| !part.trim().is_empty()).unwrap_or("");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            if !c.is_control() || c == '\t' {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            // CSI: parameters, then one final byte from '@' to '~'.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: up to BEL or ESC '\'.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' {
                        chars.next_if_eq(&'\\');
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// `url` when it is https on a sign-in host, with no user or port of its own; None otherwise.
pub fn vetted(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    if parsed.port().is_some() {
        return None;
    }
    let host = match parsed.host()? {
        url::Host::Domain(host) => host.to_ascii_lowercase(),
        _ => return None,
    };
    HOSTS
        .iter()
        .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
        .then(|| parsed.to_string())
}

/// The first web address in `line`, without the punctuation a sentence puts after it.
fn find_url(line: &str) -> Option<&str> {
    let start = line.find("https://").or_else(|| line.find("http://"))?;
    let rest = &line[start..];
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', ',', ')', '\'', '"', '>', ']']))
}

/// A device code as Codex prints it: `NJSZ-6I2YS`.
fn code_like(text: &str) -> bool {
    (6..=24).contains(&text.len())
        && text.contains('-')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && text.chars().any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
}

/// The minutes in "expires in 15 minutes".
fn expiry_minutes(lower: &str) -> Option<u64> {
    let after = &lower[lower.find("expires in ")? + "expires in ".len()..];
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits
        .parse()
        .ok()
        .filter(|_| after[digits.len()..].trim_start().starts_with("min"))
}

/// The login's usual chatter: none of it explains a failure.
fn chatter(lower: &str) -> bool {
    const SAID: &[&str] = &[
        "opening browser",
        "if the browser didn't open",
        "paste code here",
        "starting local login server",
        "if your browser did not open",
        "on a remote or headless machine",
        "open this link in your browser",
        "enter this one-time code",
        "welcome to codex",
        "warning:",
        "follow these steps",
        "never share this code",
        "continue only if you started this login",
        "openai's command-line coding agent",
        "successfully logged in",
        "login successful",
        "reading api key from stdin",
        "api key saved.",
    ];
    SAID.iter().any(|said| {
        lower
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ')
            .starts_with(said)
    })
}

/// Whether Codex could not serve its browser callback: its port is taken, or it could not bind.
pub fn port_error(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("address already in use")
        || lower.contains("addrinuse")
        || lower.contains("failed to bind")
        || (lower.contains("port") && (lower.contains("in use") || lower.contains("bind")))
}

/// The longest a message that spans lines grows, in bytes.
const MESSAGE_BYTES: usize = 600;

/// Reads a login's output a line at a time. Pure: the time comes in, so a test feeds the transcripts it recorded.
#[derive(Default)]
pub struct Parser {
    /// After "Enter this one-time code (expires in N minutes)": the code is the next line, and lasts N minutes.
    code_for: Option<u64>,
    /// Codex may print a status followed by a JSON response over several lines.
    open: Option<String>,
}

impl Parser {
    /// Only incomplete JSON keeps the buffer open. Brackets inside a string do not affect it.
    /// On a syntax error, let the caller read the current line as ordinary login output.
    fn json(&mut self, message: String) -> Option<Vec<Event>> {
        match serde_json::from_str(&message) {
            Ok(value) => Some(diagnostic::reason(&value).map(Event::Line).into_iter().collect()),
            Err(error) if error.is_eof() && message.len() < MESSAGE_BYTES => {
                self.open = Some(message);
                Some(vec![])
            }
            Err(_) => None,
        }
    }

    pub fn feed(&mut self, raw: &str, now: Instant) -> Vec<Event> {
        let clean = strip_ansi(raw);
        // Claude's prompt has no line break, so its next line starts after it.
        let line = clean
            .trim()
            .strip_prefix("Paste code here if prompted >")
            .unwrap_or(clean.trim())
            .trim();
        if line.is_empty() {
            return vec![];
        }
        if let Some(mut message) = self.open.take()
            && message.len() + 1 + line.len() <= MESSAGE_BYTES
        {
            // A literal newline invalidates an unterminated string before it can absorb the next line.
            message.push('\n');
            message.push_str(line);
            if let Some(events) = self.json(message) {
                return events;
            }
        }
        if let Some(start) = line.find(['{', '['])
            && let Some(events) = self.json(line[start..].into())
        {
            return events;
        }
        if let Some(minutes) = self.code_for
            && code_like(line)
        {
            self.code_for = None;
            return vec![Event::Code {
                code: line.into(),
                expires_at: now + Duration::from_secs(minutes.min(CODE_MINUTES) * 60),
            }];
        }
        let lower = line.to_lowercase();
        if lower.contains("one-time code") && (lower.contains("enter") || lower.contains("expires in")) {
            self.code_for = Some(expiry_minutes(&lower).unwrap_or(CODE_MINUTES));
            return vec![];
        }
        if let Some(url) = find_url(line) {
            // An endpoint in a network error is not a page to visit.
            let prefix = line.split_once(url).map_or("", |(prefix, _)| prefix);
            let context = prefix.to_ascii_lowercase();
            if !context.contains("browser")
                && ["error", "failed", "timed out"]
                    .iter()
                    .any(|word| context.contains(word))
            {
                return sentence(prefix.trim_end_matches([' ', '(', ':', '"']))
                    .map(Event::Line)
                    .into_iter()
                    .collect();
            }
            // A link that is not a sign-in host's is dropped, never offered.
            return vetted(url).map(Event::Link).into_iter().collect();
        }
        if chatter(&lower) {
            return vec![];
        }
        sentence(line).map(Event::Line).into_iter().collect()
    }
}

// ---------------------------------------------------------------- what the sign-in did

/// What a read of the login just signed in means.
#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    /// Signed in to a plan.
    Done,
    /// A new account signed in to a login another row already holds: this email.
    Duplicate(String),
    /// Signed in with no plan to pay with (a Codex API key or a free account): this name.
    NoPlan(String),
    /// The login ended, but the check that reads it failed (this error): nothing says the account has no plan.
    Unread(String),
    /// Not signed in yet: keep waiting.
    NotYet,
}

/// Two logins of one agent that are the same person's: both signed in, the same email in any case. The same comparison
/// as `duplicates`, which flags a copy that is already on the page.
pub fn same_login(a: &PlanUsage, b: &PlanUsage) -> bool {
    a.agent == b.agent
        && a.signed_in
        && b.signed_in
        && a.email
            .as_deref()
            .zip(b.email.as_deref())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// What `read` (the signing-in login) means, beside the other logins on the page. `new`: the account was made for
/// this sign-in, so a copy goes. `ended`: the login exited 0, so not signed in now means no plan, not "not yet".
pub fn finish(read: &PlanUsage, others: &[PlanUsage], new: bool, ended: bool) -> Finish {
    let name = || read.email.clone().unwrap_or_else(|| "This account".into());
    if read.signed_in {
        if new
            && let Some(other) = others
                .iter()
                .find(|other| other.account != read.account && same_login(other, read))
        {
            return Finish::Duplicate(other.email.clone().unwrap_or_else(name));
        }
        // Codex reads a ChatGPT login with no plan tier as signed in; it has nothing to pay with.
        if way(read.agent).is_some_and(|way| way.needs_tier) && read.plan.as_deref().is_none_or(str::is_empty) {
            return Finish::NoPlan(name());
        }
        return Finish::Done;
    }
    match (ended, &read.error) {
        (false, _) => Finish::NotYet,
        // A check that timed out or got no answer reads as signed out; it is not proof of no plan.
        (true, Some(error)) => Finish::Unread(error.clone()),
        (true, None) => Finish::NoPlan(name()),
    }
}

// ---------------------------------------------------------------- running it

/// What the page asks of a running login.
#[derive(PartialEq)]
pub enum Command {
    /// The code the browser showed. Its `Debug` never shows it, so it never reaches a log.
    Code(String),
    /// Codex: start again with the device code.
    DeviceCode,
    Cancel,
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Command::Code(_) => "Code(…)",
            Command::DeviceCode => "DeviceCode",
            Command::Cancel => "Cancel",
        })
    }
}

/// A running sign-in. Dropping it ends the login, as [`Runner::cancel`] does.
pub struct Runner {
    commands: UnboundedSender<Command>,
}

impl Runner {
    /// Starts the login on its own thread. Its events end with one [`Event::Exited`].
    #[doc(hidden)]
    pub fn start(options: Options) -> (Runner, UnboundedReceiver<Event>) {
        Runner::spawn(move || Ok(options))
    }

    /// Starts the login on its own thread, with the options `prepare` finds there (where the agent is, its folder).
    /// A `prepare` that fails ends it as [`Exit::NotStarted`].
    pub fn spawn(
        prepare: impl FnOnce() -> Result<Options, String> + Send + 'static,
    ) -> (Runner, UnboundedReceiver<Event>) {
        let (commands, receive) = unbounded();
        let (send, events) = unbounded();
        std::thread::spawn(move || {
            let options = match prepare() {
                Ok(options) => options,
                Err(error) => {
                    let _ = send.unbounded_send(Event::Exited(Exit::NotStarted(error)));
                    return;
                }
            };
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            match runtime {
                Ok(runtime) => runtime.block_on(run(options, receive, send)),
                Err(error) => {
                    let _ = send.unbounded_send(Event::Exited(Exit::NotStarted(error.to_string())));
                }
            }
        });
        (Runner { commands }, events)
    }

    /// A runner with no login behind it: the test reads what the page asks of it.
    #[doc(hidden)]
    pub fn fake() -> (Runner, UnboundedReceiver<Command>) {
        let (commands, receive) = unbounded();
        (Runner { commands }, receive)
    }

    /// Writes the code to the login's stdin, once. Nexus keeps no copy.
    pub fn submit_code(&self, code: String) {
        let _ = self.commands.unbounded_send(Command::Code(code));
    }

    /// Codex: "Use a code instead".
    pub fn device_code(&self) {
        let _ = self.commands.unbounded_send(Command::DeviceCode);
    }

    pub fn cancel(&self) {
        let _ = self.commands.unbounded_send(Command::Cancel);
    }
}

fn device_code(agent: SessionAgent) -> bool {
    way(agent).is_some_and(|way| way.device_code)
}

enum Attempt {
    Restart,
    Done(Exit),
}

async fn run(options: Options, mut commands: UnboundedReceiver<Command>, events: UnboundedSender<Event>) {
    let mut mode = if device_code(options.agent) {
        options.mode
    } else {
        Mode::Browser
    };
    let mut queued = VecDeque::new();
    loop {
        let deadline = tokio::time::Instant::now() + options.deadline;
        match attempt(&options, mode, deadline, &mut commands, &mut queued, &events).await {
            Attempt::Restart => mode = Mode::DeviceCode,
            Attempt::Done(exit) => {
                let _ = events.unbounded_send(Event::Exited(exit));
                return;
            }
        }
    }
}

/// Kills the login's process group, then reaps it.
async fn stop(child: &mut crate::agent_sandbox::ProbeChild) {
    let _ = tokio::time::timeout(Duration::from_secs(5), child.kill()).await;
}

/// Sends what `line` says. True when Codex's browser login cannot serve its callback.
fn read_line(parser: &mut Parser, line: &str, fallback: bool, events: &UnboundedSender<Event>) -> bool {
    let said = parser.feed(line, Instant::now());
    let port = fallback
        && said
            .iter()
            .any(|event| matches!(event, Event::Line(line) if port_error(line)));
    for event in said {
        let _ = events.unbounded_send(event);
    }
    port
}

/// Reads what is left in one of the login's pipes after it ended.
async fn drain<R: tokio::io::AsyncBufRead + Unpin>(
    lines: Option<&mut tokio::io::Lines<R>>,
    parser: &mut Parser,
    events: &UnboundedSender<Event>,
) -> bool {
    let Some(lines) = lines else { return false };
    let mut port = false;
    let deadline = tokio::time::Instant::now() + DRAIN;
    while let Ok(Ok(Some(line))) = tokio::time::timeout_at(deadline, lines.next_line()).await {
        port |= read_line(parser, &line, true, events);
    }
    port
}

async fn prepare_while_listening<T>(
    prepare: impl Future<Output = T>,
    commands: &mut UnboundedReceiver<Command>,
    queued: &mut VecDeque<Command>,
) -> Option<T> {
    tokio::pin!(prepare);
    loop {
        tokio::select! {
            biased;
            command = commands.next() => match command {
                Some(Command::Cancel) | None => return None,
                Some(other) => queued.push_back(other),
            },
            prepared = &mut prepare => return Some(prepared),
        }
    }
}

async fn attempt(
    options: &Options,
    mode: Mode,
    deadline: tokio::time::Instant,
    commands: &mut UnboundedReceiver<Command>,
    queued: &mut VecDeque<Command>,
    events: &UnboundedSender<Event>,
) -> Attempt {
    let spawn = match command(options, mode) {
        Ok(spawn) => spawn,
        Err(error) => return Attempt::Done(Exit::NotStarted(error)),
    };
    use crate::agent_sandbox::{ProbeEnd, prepare_probe, spawn_prepared_probe};
    let prepared = prepare_probe(
        &spawn,
        options.agent,
        deadline.into_std(),
        crate::agent_sandbox::ProbeEnd::Immediate,
    );
    let prepared = match prepare_while_listening(prepared, commands, queued).await {
        Some(Ok(prepared)) => prepared,
        Some(Err(error)) => return Attempt::Done(Exit::NotStarted(error.to_string())),
        None => return Attempt::Done(Exit::Cancelled),
    };
    let mut child = match spawn_prepared_probe(&prepared, deadline.into_std(), ProbeEnd::Immediate) {
        Ok(child) => child,
        Err(error) => return Attempt::Done(Exit::NotStarted(error.to_string())),
    };
    let _ = events.unbounded_send(Event::Started(mode));
    let fallback = device_code(options.agent) && mode == Mode::Browser;
    let mut stdin = child.take_stdin();
    let mut out = child.take_stdout().map(|out| BufReader::new(out).lines());
    let mut err = child.take_stderr().map(|err| BufReader::new(err).lines());
    // A JSON response on one pipe can overlap a warning on the other.
    let mut stdout = Parser::default();
    let mut stderr = Parser::default();
    loop {
        tokio::select! {
            line = async { out.as_mut().expect("guarded").next_line().await }, if out.is_some() => match line {
                Ok(Some(line)) => if read_line(&mut stdout, &line, fallback, events) {
                    stop(&mut child).await;
                    return Attempt::Restart;
                },
                _ => out = None,
            },
            line = async { err.as_mut().expect("guarded").next_line().await }, if err.is_some() => match line {
                Ok(Some(line)) => if read_line(&mut stderr, &line, fallback, events) {
                    stop(&mut child).await;
                    return Attempt::Restart;
                },
                _ => err = None,
            },
            command = async {
                match queued.pop_front() {
                    Some(command) => Some(command),
                    None => commands.next().await,
                }
            } => match command {
                Some(Command::Code(code)) => {
                    let mut bytes = code.into_bytes();
                    bytes.push(b'\n');
                    if let Some(stdin) = stdin.as_mut() {
                        let _ = stdin.write_all(&bytes).await;
                        let _ = stdin.flush().await;
                    }
                    bytes.fill(0);
                }
                Some(Command::DeviceCode) if device_code(options.agent) => {
                    stop(&mut child).await;
                    return Attempt::Restart;
                }
                Some(Command::DeviceCode) => {}
                Some(Command::Cancel) | None => {
                    stop(&mut child).await;
                    return Attempt::Done(Exit::Cancelled);
                }
            },
            status = child.wait() => {
                // What it printed last may still be in the pipes.
                let out_port = drain(out.as_mut(), &mut stdout, events).await;
                let err_port = drain(err.as_mut(), &mut stderr, events).await;
                let code = status.ok().and_then(|status| status.code());
                // A fast OAuth denial or cancellation is not a failed callback bind.
                if fallback && code != Some(0) && (out_port || err_port) {
                    return Attempt::Restart;
                }
                return Attempt::Done(Exit::Status(code));
            },
            _ = tokio::time::sleep_until(deadline) => {
                stop(&mut child).await;
                return Attempt::Done(Exit::TimedOut);
            },
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod preparation_tests {
    use super::*;

    #[tokio::test]
    async fn cancelling_preparation_keeps_queued_commands_and_drops_the_pending_start() {
        let (sender, mut commands) = unbounded();
        let (release, preparation) = tokio::sync::oneshot::channel::<()>();
        sender.unbounded_send(Command::DeviceCode).expect("queue device code");
        sender.unbounded_send(Command::Cancel).expect("cancel sign-in");
        let mut queued = VecDeque::new();
        let prepared = prepare_while_listening(preparation, &mut commands, &mut queued).await;
        assert!(prepared.is_none());
        assert!(release.send(()).is_err(), "the cancelled preparation was dropped");
        assert!(matches!(queued.pop_front(), Some(Command::DeviceCode)));
    }
}
