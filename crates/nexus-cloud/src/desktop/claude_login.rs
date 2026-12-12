//! Claude Code's own sign-in on a cloud machine: `claude auth login --claudeai` runs there, prints Anthropic's link,
//! and waits for the code the page gives. The app shows the link ([`vetted`] only), and [`Cloud::claude_code`] writes
//! the pasted code to the login's stdin once. The login itself writes `~/.claude/.credentials.json` on the machine;
//! nothing here keeps the code, and the code never reaches a log, a file or an event.
//!
//! A machine is new for every session, so this sign-in lasts one session. The variables that would bill somewhere
//! else are unset, so the login lands on the person's own Claude plan.

use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nexus_desktop_core::sign_in_link::{find_url, strip_ansi, vetted};
use nexus_remote::ssh::Target;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

use super::{CHANGED, Cloud};

/// How long the person has to finish Claude Code's sign-in.
pub const LOGIN_DEADLINE: Duration = Duration::from_secs(15 * 60);
/// How long `claude auth status --json` may take.
const STATUS_LIMIT: Duration = Duration::from_secs(60);
/// How long a stopped login may take to end.
const STOP_LIMIT: Duration = Duration::from_secs(5);

/// Claude Code's own sign-in on the machine, with nothing that bills elsewhere in its environment, no color, and no
/// browser there: the person opens the link this app shows. Its output goes to stdout, prompt included.
///
/// The login ends at its deadline (`timeout`), and with the person's window: a reader passes the pasted code in, then
/// stops the login a grace after this script's stdin closes. Nothing here keeps the code.
const LOGIN: &str = r#"PATH="$PATH:$HOME/.local/bin:$HOME/.claude/local:$HOME/.npm-global/bin:/usr/local/bin"
export PATH
unset ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN ANTHROPIC_BASE_URL ANTHROPIC_CUSTOM_HEADERS CLAUDE_CODE_USE_BEDROCK
unset CLAUDE_CODE_USE_VERTEX CLAUDE_CODE_USE_FOUNDRY CLAUDE_CODE_OAUTH_TOKEN CLAUDE_CONFIG_DIR
unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_ORG_ID OPENAI_ORGANIZATION OPENAI_PROJECT_ID
export BROWSER=true NO_COLOR=1 TERM=dumb
limit=${NEXUS_CLAUDE_LOGIN_LIMIT:-905}
grace=${NEXUS_CLAUDE_LOGIN_GRACE:-60}
dir=${TMPDIR:-/tmp}/nexus-claude-login-$$
(umask 077 && mkdir "$dir") || exit 1
fifo=$dir/code
mkfifo "$fifo" || { rmdir "$dir"; exit 1; }
exec 3<&0
login=
cleanup() { rm -rf "$dir"; }
end() { if [ -n "$login" ]; then kill -TERM "$login" 2>/dev/null; fi; cleanup; exit 1; }
trap end HUP INT TERM
trap cleanup EXIT
if command -v timeout >/dev/null 2>&1; then
  timeout -k 5 "$limit" claude auth login --claudeai < "$fifo" 2>&1 &
else
  claude auth login --claudeai < "$fifo" 2>&1 &
fi
login=$!
{ cat <&3 > "$fifo"; sleep "$grace"; kill -TERM "$login" 2>/dev/null; } >/dev/null 2>&1 &
reader=$!
wait "$login"
status=$?
kill -TERM "$reader" 2>/dev/null
exit "$status"
"#;

/// The machine's own Claude sign-in, asked without anything that would bill elsewhere (the host may hand a session a
/// plan token in its environment; this reads the machine's own login).
const STATUS: &str = r#"PATH="$PATH:$HOME/.local/bin:$HOME/.claude/local:$HOME/.npm-global/bin:/usr/local/bin"
export PATH
unset ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN ANTHROPIC_BASE_URL ANTHROPIC_CUSTOM_HEADERS CLAUDE_CODE_USE_BEDROCK
unset CLAUDE_CODE_USE_VERTEX CLAUDE_CODE_USE_FOUNDRY CLAUDE_CODE_OAUTH_TOKEN CLAUDE_CONFIG_DIR
unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_ORG_ID OPENAI_ORGANIZATION OPENAI_PROJECT_ID
export NO_COLOR=1 TERM=dumb
exec claude auth status --json 2>/dev/null
"#;

/// Whether Claude Code is signed in on a machine, and to whom (`claude auth status --json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeOnMachine {
    pub signed_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// `claude auth status --json` as [`ClaudeOnMachine`]. Anything else reads as not signed in.
pub fn parse_status(text: &str) -> ClaudeOnMachine {
    let status: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
    let signed_in = status.get("loggedIn").and_then(Value::as_bool).unwrap_or(false);
    let email = status
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|email| !email.is_empty() && signed_in)
        .map(String::from);
    ClaudeOnMachine { signed_in, email }
}

/// What one line of the sign-in says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// A link on a sign-in host: the person opens it in the browser.
    Link(String),
    /// A line that may explain a failure.
    Line(String),
}

/// What `line` says. Claude keeps its link and its prompt on lines of their own. A link that is not on a sign-in host
/// is dropped, never offered.
pub fn parse_line(line: &str) -> Option<Said> {
    let clean = strip_ansi(line);
    let line = clean
        .trim()
        .strip_prefix("Paste code here if prompted >")
        .unwrap_or(clean.trim())
        .trim();
    if line.is_empty() {
        return None;
    }
    match find_url(line) {
        Some(url) => vetted(url).map(Said::Link),
        None => Some(Said::Line(line.to_string())),
    }
}

/// Whether `line` says Claude would not take the code: the person can paste another one.
pub fn code_refused(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    ["doesn't look like", "invalid", "expired"]
        .iter()
        .any(|said| line.contains(said))
}

/// What a sign-in tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// A vetted link to open in the browser, once.
    Link(String),
    /// Signed in on the machine, as this email when Claude says it.
    Done(Option<String>),
    /// It ended without a sign-in, or the deadline passed.
    Failed(String),
}

impl Report {
    /// The `cloud:claude` payload for machine `machine`.
    pub fn payload(&self, machine: &str) -> Value {
        match self {
            Report::Link(link) => json!({ "machine": machine, "state": "link", "link": link }),
            Report::Done(email) => match email {
                Some(email) => json!({ "machine": machine, "state": "done", "email": email }),
                None => json!({ "machine": machine, "state": "done" }),
            },
            Report::Failed(error) => json!({ "machine": machine, "state": "failed", "error": error }),
        }
    }
}

/// One sign-in on a machine: Claude Code's process and the stdin the code goes to.
pub struct Login {
    child: tokio::process::Child,
    stdin: Option<CodeInput>,
    /// A code went in, so Claude can refuse it.
    sent: Arc<AtomicBool>,
}

/// The sign-in's stdin, for the one code the person pastes. It says when a code went in, so a refusal from Claude can
/// end the sign-in at once.
pub struct CodeInput {
    stdin: tokio::process::ChildStdin,
    sent: Arc<AtomicBool>,
}

impl CodeInput {
    /// Writes `code` and a newline, once. The bytes are zeroed after the write.
    pub async fn send(mut self, code: String) -> Result<(), String> {
        let mut bytes = code.into_bytes();
        while bytes.last().is_some_and(u8::is_ascii_whitespace) {
            bytes.pop();
        }
        bytes.push(b'\n');
        self.sent.store(true, Ordering::SeqCst);
        let written = async {
            self.stdin.write_all(&bytes).await?;
            self.stdin.flush().await
        }
        .await;
        bytes.fill(0);
        written.map_err(|_| "Claude's sign-in did not take the code. Try again.".to_string())
    }
}

impl Login {
    /// Starts Claude Code's own sign-in on `target`.
    pub fn start(target: &Target) -> Result<Login, String> {
        let mut command = target.command(LOGIN, &[])?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| format!("Could not run ssh: {e}. Is OpenSSH installed?"))?;
        let sent = Arc::new(AtomicBool::new(false));
        let stdin = child.stdin.take().map(|stdin| CodeInput {
            stdin,
            sent: sent.clone(),
        });
        Ok(Login { child, stdin, sent })
    }

    /// Its stdin, for the code the person pastes. Taken once, so a code goes there once.
    pub fn code_input(&mut self) -> Option<CodeInput> {
        self.stdin.take()
    }

    /// Reads it to its end, then asks the machine whether Claude is signed in. `report` hears a link once, then `done`
    /// or `failed`. `deadline` bounds the wait for the person. A code Claude refuses ends the sign-in at once, with
    /// Claude's line; the deadline reports Claude's last line when it said one.
    pub async fn run(mut self, target: &Target, deadline: Duration, report: impl Fn(Report)) {
        let mut last = String::new();
        let mut linked = false;
        let refused = match self.child.stdout.take() {
            Some(out) => {
                let mut lines = tokio::io::BufReader::new(out).lines();
                match tokio::time::timeout(deadline, async {
                    while let Ok(Some(line)) = lines.next_line().await {
                        match parse_line(&line) {
                            Some(Said::Link(link)) if !linked => {
                                linked = true;
                                report(Report::Link(link));
                            }
                            Some(Said::Line(line)) => {
                                last = line.clone();
                                if self.sent.load(Ordering::SeqCst) && code_refused(&line) {
                                    return Some(line);
                                }
                            }
                            _ => {}
                        }
                    }
                    None
                })
                .await
                {
                    Ok(refused) => refused,
                    Err(_) => {
                        self.stop().await;
                        report(Report::Failed(if last.is_empty() {
                            "The Claude sign-in expired.".into()
                        } else {
                            last
                        }));
                        return;
                    }
                }
            }
            None => None,
        };
        if let Some(line) = refused {
            self.stop().await;
            report(Report::Failed(line));
            return;
        }
        let ended = matches!(
            tokio::time::timeout(STOP_LIMIT, self.child.wait()).await,
            Ok(Ok(status)) if status.success()
        );
        if !ended {
            report(Report::Failed(if last.is_empty() {
                "Claude's sign-in did not finish.".into()
            } else {
                last
            }));
            return;
        }
        match status(target).await {
            Ok(machine) if machine.signed_in => report(Report::Done(machine.email)),
            Ok(_) => report(Report::Failed("Claude did not finish the sign-in.".into())),
            Err(error) => report(Report::Failed(error)),
        }
    }

    /// Ends the sign-in now.
    async fn stop(&mut self) {
        let _ = self.child.start_kill();
        let _ = tokio::time::timeout(STOP_LIMIT, self.child.wait()).await;
    }
}

/// `claude auth status --json` on the machine.
pub async fn status(target: &Target) -> Result<ClaudeOnMachine, String> {
    let output = target.run(STATUS, &[], None, STATUS_LIMIT).await?;
    read_status(&output.stdout)
}

/// Its answer, whatever its exit status: Claude exits 1 when it is signed out. Only output that is not JSON is an
/// error.
fn read_status(stdout: &str) -> Result<ClaudeOnMachine, String> {
    if serde_json::from_str::<Value>(stdout.trim()).is_err() {
        return Err("Claude Code is not installed on this machine, or did not answer.".into());
    }
    Ok(parse_status(stdout))
}

impl Cloud {
    /// Starts Claude Code's own sign-in on machine `id`: the link arrives on `cloud:claude`, then `done` or `failed`.
    /// A second call replaces the first.
    pub async fn claude_login(&self, id: &str) -> Result<(), String> {
        let owner = self.inner.owner()?;
        let target = self.awake_as(owner, id).await?;
        let live = self.inner.live_get(id).ok_or_else(|| CHANGED.to_string())?;
        let mut login = Login::start(&target)?;
        let stdin = login.code_input();
        // The last sign-in on this machine stops, and this one takes the code.
        if let Some(old) = live.claude.lock().ok().and_then(|mut c| c.take()) {
            old.abort();
        }
        *live.claude_code.lock().await = stdin;
        let env = self.inner.env.clone();
        let weak = self.inner.me.clone();
        let machine = id.to_string();
        let task = self.inner.runtime.spawn(async move {
            // Nothing of it reaches the app once the person left the sign-in.
            let owned = || weak.upgrade().is_some_and(|inner| inner.owns(owner));
            login
                .run(&target, LOGIN_DEADLINE, |report| {
                    if owned() {
                        env.emit("cloud:claude", report.payload(&machine));
                    }
                })
                .await;
        });
        // Kept with the machine, so an end of the sign-in stops it; stopped now if that already happened.
        let kept = self.inner.while_owner(owner, || {
            if let Some(old) = live.claude.lock().ok().and_then(|mut c| c.replace(task.abort_handle())) {
                old.abort();
            }
        });
        if kept.is_none() {
            task.abort();
            return Err(CHANGED.into());
        }
        Ok(())
    }

    /// Gives the pasted code to the sign-in on machine `id`, once. The code is never logged, stored or reported.
    pub async fn claude_code(&self, id: &str, code: String) -> Result<(), String> {
        let owner = self.inner.owner()?;
        let live = self.inner.live_get(id).ok_or_else(|| CHANGED.to_string())?;
        let running = live
            .claude
            .lock()
            .ok()
            .and_then(|sign_in| sign_in.as_ref().map(|sign_in| !sign_in.is_finished()))
            .unwrap_or(false);
        if !running {
            return Err("Claude's sign-in on this machine is not waiting for a code.".into());
        }
        let Some(input) = live.claude_code.lock().await.take() else {
            return Err("This sign-in already got a code.".into());
        };
        input.send(code).await?;
        self.inner.still(owner)?;
        Ok(())
    }

    /// Whether Claude Code is signed in on machine `id`, and to whom.
    pub async fn claude_status(&self, id: &str) -> Result<ClaudeOnMachine, String> {
        let owner = self.inner.owner()?;
        let target = self.awake_as(owner, id).await?;
        let machine = status(&target).await?;
        self.inner.still(owner)?;
        Ok(machine)
    }
}
