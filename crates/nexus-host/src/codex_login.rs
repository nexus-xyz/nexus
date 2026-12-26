//! `nexus-host codex-login <host folder> <codex> <arguments>`: Codex's app-server on the ChatGPT login of a
//! cloud machine's session ([`crate::plan_login`]). The host starts it in Codex's place, and only for such a session.
//!
//! It passes each line between the workbench and Codex, and takes this run's own tokens out of Codex's: a session's
//! history is made of those lines. It adds two things:
//!
//! - after the workbench's `initialized`, it signs Codex in (`account/login/start`, `chatgptAuthTokens`) and holds the
//!   workbench's next lines until Codex answers, so no thread starts signed out;
//! - when Codex asks for a new token (`account/chatgptAuthTokens/refresh`), it asks Nexus and answers Codex. The
//!   workbench never sees either. A new token for another account is refused: the turn ends on the one it began on, and
//!   Codex signs in to the other before its next turn.
//!
//! The access token is in this process's memory and on Codex's input: never in an argument, a variable, a file or a
//! message. The refresh token never leaves Nexus, so this process has none.

use std::collections::VecDeque;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use futures::future::{BoxFuture, FutureExt as _};
use futures::stream::{FuturesUnordered, StreamExt as _};
use nexus_workbench::event::SessionAgent;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader};

use crate::plan_login::{FromNexus, PlanLogin};
use crate::secrets::{HistorySecrets, UNAVAILABLE};

/// The command's name.
pub const COMMAND: &str = "codex-login";

/// The id of this process's own request. The workbench's ids are numbers.
const LOGIN_ID: &str = "nexus-plan-login";

/// How long the end waits for the rest of Codex's error output.
const LAST_WORDS: Duration = Duration::from_secs(1);

const REFRESH: &str = "account/chatgptAuthTokens/refresh";

/// How long Codex's request for a new token waits for Nexus. Codex itself gives up after 10 seconds and then reads no
/// answer: an answer sent in time keeps the token here and the one Codex holds the same.
const RENEW_WAIT: Duration = Duration::from_secs(8);

/// What Codex hears when Nexus gave no new token in time.
const NOT_RENEWED: &str = "Nexus did not renew the ChatGPT login in time. Nothing changed about who pays. Send your \
                           message again.";

/// What Codex hears when the person picked another account while a turn ran.
const OTHER_ACCOUNT: &str = "This session's ChatGPT account changed while the turn ran, so the turn ended. Send your \
                             message again to go on with the other account.";

/// Gives the login now, or a newer one than the version it names.
pub trait Source: Send + Sync {
    fn login(&self, refused: Option<String>) -> BoxFuture<'static, Result<PlanLogin, String>>;
}

impl Source for FromNexus {
    fn login(&self, refused: Option<String>) -> BoxFuture<'static, Result<PlanLogin, String>> {
        let source = self.clone();
        async move {
            source
                .fetch(SessionAgent::Codex, refused.as_deref())
                .await?
                .ok_or_else(|| "This session has no ChatGPT login any more. Pick one, then try again.".into())
        }
        .boxed()
    }
}

/// Puts this command in front of Codex in `spawn`. `host` is this binary, and `data` the host's folder.
pub fn wrap(spawn: &mut nexus_workbench::process::Spawn, host: &Path, data: &Path) {
    let codex = std::mem::replace(&mut spawn.program, host.to_path_buf());
    let own = [COMMAND.to_string(), text(data), text(&codex)];
    spawn.args.splice(0..0, own);
}

/// Whether [`wrap`] made `spawn`.
pub fn wraps(spawn: &nexus_workbench::process::Spawn) -> bool {
    spawn.args.first().is_some_and(|arg| arg == COMMAND)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The command: `args` are what follows its name. Answers Codex's exit code.
pub async fn command(args: &[String]) -> Result<i32, String> {
    let [data, codex, args @ ..] = args else {
        return Err("codex-login needs the host's folder and Codex".into());
    };
    nexus_client::install_tls();
    crate::cloud::keep_memory_private();
    let mut child = nexus_workbench::process::async_command(codex)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("Could not start {codex}: {error}"))?;
    let (Some(input), Some(output), Some(errors)) = (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err("Codex has no input or output".into());
    };
    ignore_end_signals();
    let source = FromNexus::in_dir(Path::new(data));
    let given = HistorySecrets::default();
    let said = nexus_task::spawn(errors_without(
        given.clone(),
        BufReader::new(errors),
        tokio::io::stderr(),
    ));
    let ends = Ends {
        from_app: BufReader::new(tokio::io::stdin()),
        to_app: tokio::io::stdout(),
        from_codex: BufReader::new(output),
        to_codex: Some(input),
        given,
    };
    ends.carry(&source).await?;
    let status = child.wait().await.map_err(|error| error.to_string())?;
    // Its last words. A process that Codex left behind can hold the pipe open: not for long here.
    let _ = tokio::time::timeout(LAST_WORDS, said).await;
    Ok(code(status))
}

/// The workbench ends the whole process group. Codex gets the same signal and ends by itself: this process stays to
/// pass on its last lines, and ends with it.
fn ignore_end_signals() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        for kind in [SignalKind::terminate(), SignalKind::interrupt(), SignalKind::hangup()] {
            // Registered: the signal no longer ends this process. Nothing reads it.
            if let Err(error) = signal(kind) {
                eprintln!("nexus-host: a signal could not be held: {error}");
            }
        }
    }
}

fn code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128 + signal;
    }
    status.code().unwrap_or(1)
}

/// The four ends this process reads and writes.
struct Ends<AppIn, AppOut, CodexOut, CodexIn> {
    from_app: AppIn,
    to_app: AppOut,
    from_codex: CodexOut,
    /// None once the workbench closed its end: Codex then ends.
    to_codex: Option<CodexIn>,
    /// Every token of this run: Codex's lines reach the session's history without them.
    given: HistorySecrets,
}

/// Where the sign-in is.
#[derive(PartialEq)]
enum SignIn {
    /// The workbench did not say `initialized` yet.
    Before,
    /// Codex did not answer yet: the workbench's lines wait.
    Asked,
    Done,
}

impl<AppIn, AppOut, CodexOut, CodexIn> Ends<AppIn, AppOut, CodexOut, CodexIn>
where
    AppIn: AsyncBufRead + Unpin,
    AppOut: AsyncWrite + Unpin,
    CodexOut: AsyncBufRead + Unpin,
    CodexIn: AsyncWrite + Unpin,
{
    /// Carries lines until Codex closes its output.
    async fn carry(mut self, source: &dyn Source) -> Result<(), String> {
        let mut login = source.login(None).await?;
        let tokens_given = self.given.clone();
        tokens_given.remember([login.token.as_str()]);
        let mut sign_in = SignIn::Before;
        // The person picked another account in a turn: the next turn begins with it.
        let mut other_account = false;
        let mut held: VecDeque<Vec<u8>> = VecDeque::new();
        // The new tokens Codex waits for: each request's id, and Nexus's answer.
        let mut refreshes: FuturesUnordered<BoxFuture<'static, (Value, Result<PlanLogin, String>)>> =
            FuturesUnordered::new();
        let (mut app_line, mut codex_line) = (Vec::new(), Vec::new());
        loop {
            tokio::select! {
                read = self.from_app.read_until(b'\n', &mut app_line), if self.to_codex.is_some() => {
                    if read.map_err(|error| error.to_string())? == 0 {
                        self.to_codex = None;
                        continue;
                    }
                    let line = std::mem::take(&mut app_line);
                    match sign_in {
                        SignIn::Asked => held.push_back(line),
                        SignIn::Done if other_account && method_in(&line).as_deref() == Some("turn/start") => {
                            login = source.login(None).await?;
                            tokens_given.remember([login.token.as_str()]);
                            other_account = false;
                            self.tell_codex(&sign_in_line(&login)).await;
                            sign_in = SignIn::Asked;
                            held.push_back(line);
                        }
                        SignIn::Done => self.tell_codex(&line).await,
                        SignIn::Before => {
                            let ready = method_in(&line).as_deref() == Some("initialized");
                            self.tell_codex(&line).await;
                            if ready {
                                self.tell_codex(&sign_in_line(&login)).await;
                                sign_in = SignIn::Asked;
                            }
                        }
                    }
                }
                read = self.from_codex.read_until(b'\n', &mut codex_line) => {
                    if read.map_err(|error| error.to_string())? == 0 {
                        return Ok(());
                    }
                    let line = std::mem::take(&mut codex_line);
                    match ours(&line) {
                        Some(Ours::SignedIn(answer)) => {
                            answer?;
                            sign_in = SignIn::Done;
                            for line in held.drain(..) {
                                self.tell_codex(&line).await;
                            }
                        }
                        Some(Ours::Refresh(id)) => {
                            let asked = tokio::time::timeout(RENEW_WAIT, source.login(Some(login.version.clone())));
                            let answer = async move { (id, asked.await.unwrap_or_else(|_| Err(NOT_RENEWED.into()))) };
                            refreshes.push(answer.boxed());
                        }
                        None => {
                            let line = without(&tokens_given, line)?;
                            self.to_app.write_all(&line).await.map_err(|error| error.to_string())?;
                            self.to_app.flush().await.map_err(|error| error.to_string())?;
                        }
                    }
                }
                Some((id, answer)) = refreshes.next(), if !refreshes.is_empty() => {
                    let reply = match answer {
                        Ok(newer) if !newer.is_same_login(&login) => {
                            other_account = true;
                            json!({ "id": id, "error": { "code": -32000, "message": OTHER_ACCOUNT } })
                        }
                        Ok(newer) => {
                            login = newer;
                            tokens_given.remember([login.token.as_str()]);
                            json!({ "id": id, "result": tokens(&login) })
                        }
                        Err(why) => json!({ "id": id, "error": { "code": -32000, "message": why } }),
                    };
                    self.tell_codex(&line_of(&reply)).await;
                }
            }
        }
    }

    /// Codex may end while a line is on its way: its closed output then ends the loop.
    async fn tell_codex(&mut self, line: &[u8]) {
        if let Some(codex) = &mut self.to_codex {
            let written = async {
                codex.write_all(line).await?;
                codex.flush().await
            };
            if let Err(error) = written.await {
                eprintln!("nexus-host: Codex took no more input: {}", error.kind());
            }
        }
    }
}

/// `line` with each of `secrets` taken out.
fn without(secrets: &HistorySecrets, line: Vec<u8>) -> Result<Vec<u8>, String> {
    let redactor = secrets.snapshot();
    redactor.require_available().map_err(|_| UNAVAILABLE)?;
    let hidden = std::str::from_utf8(&line).ok().and_then(|text| redactor.text(text));
    Ok(hidden.map_or(line, String::into_bytes))
}

/// Passes on what Codex writes to its error output, without the tokens of this run: the workbench can show it.
async fn errors_without(given: HistorySecrets, mut errors: impl AsyncBufRead + Unpin, mut to: impl AsyncWrite + Unpin) {
    let mut line = Vec::new();
    // Read to its end whatever happens: Codex must not wait for a full pipe.
    while errors.read_until(b'\n', &mut line).await.is_ok_and(|read| read > 0) {
        // A line that is not all text is read as text anyway, so that a token beside the odd byte is found.
        let text = String::from_utf8_lossy(&std::mem::take(&mut line)).into_owned();
        if let Ok(clean) = without(&given, text.into_bytes()) {
            let _ = to.write_all(&clean).await;
            let _ = to.flush().await;
        }
    }
}

/// A line of Codex's that is for this process.
enum Ours {
    SignedIn(Result<(), String>),
    Refresh(Value),
}

/// Reads only a line that can be ours: Codex's others pass unread.
fn ours(line: &[u8]) -> Option<Ours> {
    if !holds(line, LOGIN_ID) && !holds(line, REFRESH) {
        return None;
    }
    let message: Value = serde_json::from_slice(line).ok()?;
    let id = message.get("id")?;
    if message.get("method").and_then(Value::as_str) == Some(REFRESH) {
        return Some(Ours::Refresh(id.clone()));
    }
    if id != LOGIN_ID {
        return None;
    }
    // Codex's own words could repeat what it was given: only its code is told.
    let answer = message.get("error").map_or(Ok(()), |error| {
        Err(format!(
            "Codex did not take the ChatGPT login (error {}). Update Codex, or pick another login.",
            error.get("code").and_then(Value::as_i64).unwrap_or_default()
        ))
    });
    Some(Ours::SignedIn(answer))
}

fn holds(line: &[u8], text: &str) -> bool {
    line.windows(text.len()).any(|part| part == text.as_bytes())
}

fn method_in(line: &[u8]) -> Option<String> {
    let message: Value = serde_json::from_slice(line).ok()?;
    Some(message.get("method")?.as_str()?.to_string())
}

/// The login as Codex's protocol has it.
fn tokens(login: &PlanLogin) -> Value {
    json!({
        "accessToken": login.token,
        "chatgptAccountId": login.account_id,
        "chatgptPlanType": login.plan,
    })
}

fn sign_in_line(login: &PlanLogin) -> Vec<u8> {
    let mut params = tokens(login);
    params["type"] = json!("chatgptAuthTokens");
    line_of(&json!({ "id": LOGIN_ID, "method": "account/login/start", "params": params }))
}

fn line_of(message: &Value) -> Vec<u8> {
    format!("{message}\n").into_bytes()
}

#[cfg(test)]
#[path = "codex_login_tests.rs"]
mod tests;
