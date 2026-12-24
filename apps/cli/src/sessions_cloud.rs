//! `nexus sessions` for cloud sessions (`cs_…`), under the person's sign-in: over Gateway's core protocol
//! (`docs/protocol`) with the client every Nexus app uses. A Gateway without the protocol, or a network that lets no
//! WebSocket through, is reached over REST instead. Both give the shapes of the app's own sessions, so a script reads
//! one kind of answer.

use std::cell::OnceCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use nexus_client::agent_routes;
use nexus_client::sessions::{self as rest, Location, State};
use nexus_protocol::Operation;
use nexus_protocol::args::{
    AnswerSessionPromptArgs, ListSessionEventsArgs, ListSessionsArgs, SendSessionMessageArgs, SessionArgs,
    SessionCommandArgs, WatchSessionsArgs,
};
use nexus_protocol::ops::{
    AnswerSessionPrompt, GetSession, InterruptSession, ListSessionEvents, ListSessions, SendSessionMessage,
};
use nexus_protocol::rows::{PlaceKind, SessionKind, SessionRow, SessionState};
use nexus_protocol::session::{EventBody, SessionPush, StoredEvent};
use nexus_protocol::turns::{Decision, OpenPrompt, PromptKind};
use nexus_protocol::wire::Seq;
use nexus_protocol_client::transport::{TokioTransport, Transport};
use nexus_protocol_client::{CallError, Client as Core, Config as CoreConfig, Status, TokioRuntime, Watch, WatchItem};
use nexus_task::SpawnBoxed as _;
use nexus_workbench::event::WbEvent;
use nexus_workbench::shown_turns;
use serde_json::{Value, json};

use super::{SESSION_NOT_FOUND, number, person_only, print_list, print_shown, text_of};
use crate::Context;
use crate::args::Args;
use crate::cli::cli_client_with_timeout;
use crate::client::Client;
use crate::config::Config;
use crate::error::{CliError, Error, Result, usage};
use crate::json::{pretty, s};
use crate::safe_text::safe_text;
use crate::sessions_wait;
use crate::style::Style;

/// How long the socket may take to come up before the command goes on over REST.
const CONNECT: Duration = Duration::from_secs(5);
/// How long one read or change may take.
const ANSWER: Duration = Duration::from_secs(30);
/// What a wait's last read may take past its deadline.
const LAST_READ: Duration = Duration::from_secs(3);
/// The events in one page, on both ways.
const PAGE: u64 = 100;
/// The most events read back to find the turns to show.
const MOST_EVENTS: u64 = 2_000;
/// How soon a wait reads again when a turn ended and the session's row does not say so yet.
const SETTLE: Duration = Duration::from_secs(1);
const LIST_LIMIT: u64 = 50;
const MOST_LISTED: u64 = 200;

/// Runs a command that names a cloud session, or `list --cloud`. None: it is not about cloud sessions.
pub fn cloud_command(
    words: &[String],
    ctx: &Context,
    config: &Config,
    args: &Args,
    json: bool,
    style: &Style,
) -> Result<Option<i32>> {
    let action = words.first().map_or("list", String::as_str);
    if action == "list" && args.has("cloud") {
        return list(ctx, config, args, json, style).map(Some);
    }
    let Some(id) = words.get(1).filter(|word| rest::valid_id(word)) else {
        return Ok(None);
    };
    on_one(words, ctx, args, json, style, || Ok((Cloud::open(config)?, id.clone())))
}

/// `show`, `wait`, `send` and `stop` on the session `open` gives, which it opens once the command's own words are
/// checked. None: another command.
pub(super) fn on_one(
    words: &[String],
    ctx: &Context,
    args: &Args,
    json: bool,
    style: &Style,
    open: impl FnOnce() -> Result<(Cloud, String)>,
) -> Result<Option<i32>> {
    let print = |value: &Value| ctx.io.out(&pretty(value));
    match words.first().map_or("list", String::as_str) {
        "show" => {
            let turns = number(args, "turns")?.unwrap_or(3).clamp(1, 20);
            let (mut sessions, id) = open()?;
            let shown = sessions.show(&id, turns as usize)?;
            if json {
                print(&shown);
            } else {
                print_shown(ctx, style, &shown);
            }
        }
        "wait" => {
            let (sessions, id) = open()?;
            return sessions_wait::cloud_command(ctx, style, &id, args, sessions).map(Some);
        }
        "send" => {
            const USAGE: &str = "nexus sessions send <id> \"<message>\"";
            let text = text_of(ctx, words.get(2), "message", USAGE)?;
            if args.flags.contains_key("key") || args.has("key") {
                return usage(
                    "--key is for a session in Nexus for desktop; leave it out.",
                    Some(USAGE),
                );
            }
            person_only(ctx, "send")?;
            let (sessions, id) = open()?;
            sessions.send(&id, &text)?;
            if json {
                print(&json!({"sent": true, "sessionId": id}));
            } else {
                ctx.io.out(&format!("Sent to {id}."));
            }
        }
        "stop" => {
            person_only(ctx, "stop")?;
            let (sessions, id) = open()?;
            sessions.stop_turn(&id)?;
            if json {
                print(&json!({"stopped": true, "sessionId": id}));
            } else {
                ctx.io.out(&format!("Stopped {id}."));
            }
        }
        "answer" => {
            let allow = match words.get(2).map(String::as_str) {
                Some("yes") => true,
                Some("no") => false,
                _ => return usage("Answer yes or no.", Some(ANSWER_USAGE)),
            };
            if args.has("request") {
                return usage("--request needs a value.", Some(ANSWER_USAGE));
            }
            person_only(ctx, "answer")?;
            let (sessions, id) = open()?;
            let asked = sessions.answer(&id, allow, words.get(3).cloned(), args.flag_set("request"))?;
            if json {
                print(&json!({"answered": if allow { "yes" } else { "no" }, "sessionId": id, "request": asked}));
            } else {
                let summary = safe_text(s(&asked, "summary").unwrap_or_default());
                ctx.io
                    .out(&format!("{} {summary}", if allow { "Allowed:" } else { "Refused:" }));
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(0))
}

pub(super) const ANSWER_USAGE: &str = "nexus sessions answer <id|name|title> <yes|no> [\"<message>\"] [--request ID]";

/// Adds each prompt's `tool` and `input` from its event: a prompt's summary can be the agent's own words, and the person
/// must see what they allow.
fn with_inputs<'a>(mut asks: Vec<Value>, events: impl Iterator<Item = &'a WbEvent>) -> Value {
    for event in events {
        if let WbEvent::Approval {
            request_id,
            tool,
            input,
            ..
        } = event
            && let Some(asked) = asks.iter_mut().find(|asked| asked["requestId"] == request_id.as_str())
        {
            asked["tool"] = json!(tool);
            asked["input"] = input.clone();
        }
    }
    Value::Array(asks)
}

/// What a session asks the person, as `show` and `answer` print it.
fn asked(prompt: &OpenPrompt) -> Value {
    json!({"requestId": prompt.request_id, "kind": prompt.kind.as_str(), "summary": prompt.summary})
}

fn list(ctx: &Context, config: &Config, args: &Args, json: bool, style: &Style) -> Result<i32> {
    const USAGE: &str = "nexus sessions list --cloud [--archived] [--limit N] [--json]";
    for flag in ["project", "pr"] {
        if args.flags.contains_key(flag) || args.has(flag) {
            return usage(
                format!("--{flag} is for sessions in Nexus for desktop; leave it out with --cloud."),
                Some(USAGE),
            );
        }
    }
    let limit = number(args, "limit")?.unwrap_or(LIST_LIMIT).clamp(1, MOST_LISTED) as usize;
    let sessions = Cloud::open(config)?.list(args.has("archived"), limit)?;
    if json {
        ctx.io.out(&pretty(&json!({"sessions": sessions})));
    } else if sessions.is_empty() {
        ctx.io.out("No cloud sessions.");
    } else {
        print_list(ctx, style, &sessions);
    }
    Ok(0)
}

/// The core protocol's connection, on a runtime of its own: the CLI is not async.
pub(super) struct Link {
    /// The session's events while a wait pauses. `Some(None)`: the server ended the watch.
    watch: Option<Option<Watch<SessionPush>>>,
    core: Core,
    runtime: tokio::runtime::Runtime,
}

impl Link {
    /// None when the first try fails: the caller goes on over REST, whose errors say what is wrong.
    fn open(base: &str, token: &str, within: Duration) -> Option<Link> {
        let base = base.trim_end_matches('/').replacen("http", "ws", 1);
        let transport = TokioTransport::new(format!("{base}{}", agent_routes::CORE)).ok()?;
        Link::over(transport, token, within)
    }

    pub(super) fn over(transport: impl Transport, token: &str, within: Duration) -> Option<Link> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .ok()?;
        let config = CoreConfig::new("cli", crate::VERSION, token.to_owned());
        let (core, driver) = Core::new(config, transport, TokioRuntime::default());
        drop(runtime.handle().spawn_boxed(driver.run()));
        let up = runtime.block_on(async {
            let mut changes = Box::pin(core.status_changes());
            let first = async {
                while let Some(status) = changes.next().await {
                    match status {
                        Status::Connecting => {}
                        Status::Up => return true,
                        Status::Waiting { .. } | Status::Stopped { .. } | Status::Closed => return false,
                    }
                }
                false
            };
            tokio::time::timeout(within, first).await.unwrap_or(false)
        });
        up.then_some(Link {
            watch: None,
            core,
            runtime,
        })
    }

    pub(super) fn call<O: Operation>(
        &self,
        args: &O::Args,
        within: Duration,
    ) -> std::result::Result<O::Answer, CallError> {
        let answer = self.core.call::<O>(args);
        self.runtime
            .block_on(async { tokio::time::timeout(within, answer).await })
            .unwrap_or(Err(CallError::TimedOut))
    }
}

/// A read's answer over the socket. None: read it over REST, because the socket is gone or this Gateway does not offer
/// the operation there.
fn read<T>(answer: std::result::Result<T, CallError>) -> Result<Option<T>> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if error.code().is_none_or(|code| code == "unknown_call") => Ok(None),
        Err(error) => Err(refused(&error)),
    }
}

/// A change's answer over the socket. None: it did not happen, and REST can do it. With no answer it may have happened,
/// so it never goes out a second time.
pub(super) fn changed<T>(answer: std::result::Result<T, CallError>) -> Result<Option<T>> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(CallError::NotConnected) => Ok(None),
        Err(error) if error.code() == Some("unknown_call") => Ok(None),
        Err(error @ (CallError::Lost | CallError::TimedOut | CallError::Unreadable(_))) => Err(CliError::hint(
            format!("{error} It may have worked."),
            "Look with `nexus sessions show <id>` before you run it again.",
        )
        .into()),
        Err(error) => Err(refused(&error)),
    }
}

fn refused(error: &CallError) -> Error {
    let refusal = CliError::new(error.to_string());
    if error.code() == Some("session_not_found") {
        refusal.with_code(SESSION_NOT_FOUND).into()
    } else {
        refusal.into()
    }
}

/// The events held so far: every stored one after `from`, up to `to`.
#[derive(Default)]
struct Tail {
    from: u64,
    to: u64,
    events: Vec<(u64, WbEvent)>,
}

/// Stored events in order, and the last stored number (`head`).
#[derive(Default)]
struct Page {
    /// An event that Gateway did not keep, or of a kind this CLI does not know, has its number only.
    events: Vec<(u64, Option<WbEvent>)>,
    head: u64,
}

/// What a session's row says beside its turns.
struct Facts {
    summary: Value,
    /// Gateway's words: `starting`, `running`, `stopped` or `failed`.
    state: String,
    /// A message waits, or a turn runs.
    working: bool,
    /// What waits for the person's answer ([`asked`]).
    asks: Vec<Value>,
    /// The session's machine and thread, for its history over REST.
    history: Option<(String, String)>,
    error: Option<String>,
}

/// What a pause ended with.
enum News {
    /// Something that can end the wait.
    Look,
    /// The session's numbers start again.
    Restarted,
    /// The server ended the watch.
    Over,
}

/// A turn's start or end, or a question: what changes a wait's answer. An event too new for this CLI counts.
fn matters(stored: &StoredEvent) -> bool {
    let EventBody::Known(event) = &stored.event else {
        return matches!(stored.event, EventBody::Unknown(_));
    };
    matches!(
        **event,
        WbEvent::User { .. } | WbEvent::TurnEnd { .. } | WbEvent::Approval { .. } | WbEvent::ApprovalResolved { .. }
    )
}

/// A row in the shape of the app's own sessions, without its status.
pub(super) fn summary_of_row(row: &SessionRow) -> Value {
    json!({
        "id": row.id, "title": row.title, "cloud": row.place.kind == PlaceKind::Cloud, "agent": row.agent, "model": row.model,
        "project": row.project.as_ref().map(|id| json!({"id": id})), "parentId": row.parent,
        "name": row.name.as_deref().filter(|name| !name.is_empty()), "permissionMode": row.mode,
        "archived": row.archived, "createdAt": row.created_at, "updatedAt": row.updated_at,
    })
}

/// The same from Gateway's REST answer, which says less.
fn summary_of_session(session: &rest::Session) -> Value {
    json!({
        "id": session.id, "title": session.title, "cloud": true, "agent": session.agent, "model": session.model,
        "status": state_status(state_word(session.state)), "parentId": session.parent_session_id,
    })
}

fn state_word(state: State) -> &'static str {
    match state {
        State::Starting => "starting",
        State::Running => "running",
        State::Stopped => "stopped",
        State::Failed => "failed",
    }
}

/// Gateway's word for a state, as the app says it.
fn state_status(state: &str) -> &str {
    if state == "failed" { "error" } else { state }
}

/// A listed session's status, by its row alone.
pub(super) fn row_status(row: &SessionRow) -> &str {
    match row.state {
        SessionState::Running if row.open_prompts > 0 => "approval",
        SessionState::Running if !row.busy && row.queued == 0 => "idle",
        _ => state_status(row.state.as_str()),
    }
}

/// No such session, said the same over both ways: which one, with the code that ends a wait.
fn not_found(error: Error, id: &str) -> Error {
    match error {
        Error::Core(core) if core.status == 404 => no_session(id),
        Error::Cli(refusal) if refusal.code == Some(SESSION_NOT_FOUND) => no_session(id),
        error => error,
    }
}

fn no_session(id: &str) -> Error {
    CliError::new(format!("No session {id}."))
        .with_code(SESSION_NOT_FOUND)
        .into()
}

/// A 404 for the list: this Gateway has no cloud sessions.
fn sessions_off(error: Error) -> Error {
    match error {
        Error::Core(core) if core.status == 404 => CliError::new("Cloud sessions are off on this Gateway.").into(),
        error => error,
    }
}

/// Sessions behind the core protocol: the person's cloud sessions, or this computer's own engine's
/// ([`Cloud::on_engine`]).
pub struct Cloud {
    /// Which sessions these are. Only Gateway has REST to go on over.
    place: PlaceKind,
    url: String,
    token: String,
    /// The host's folder, on a machine whose host redacts what the agent sends.
    redaction: Option<PathBuf>,
    /// None inside: this Gateway is reached over REST.
    link: OnceCell<Option<Link>>,
    /// When a wait ends.
    until: Option<Instant>,
    tail: Option<Tail>,
    /// The last read saw a turn's end that the session's row does not say yet.
    settling: bool,
}

impl Cloud {
    /// Nothing is sent before the first read or change.
    fn open(config: &Config) -> Result<Cloud> {
        let Some(token) = config.api_key.clone() else {
            return Err(CliError::hint(
                "You are not logged in.",
                format!("Run `nexus auth login --url {}`.", config.url),
            )
            .into());
        };
        Ok(Cloud {
            place: PlaceKind::Cloud,
            url: config.url.clone(),
            token,
            redaction: crate::host_redaction::host_dir(config),
            link: OnceCell::new(),
            until: None,
            tail: None,
            settling: false,
        })
    }

    /// This computer's engine, over the connection `link`.
    pub(super) fn on_engine(link: Link) -> Cloud {
        Cloud {
            place: PlaceKind::Local,
            url: String::new(),
            token: String::new(),
            redaction: None,
            link: OnceCell::from(Some(link)),
            until: None,
            tail: None,
            settling: false,
        }
    }

    /// The engine's connection, for what only its sessions have.
    pub(super) fn engine_link(&self) -> Option<&Link> {
        self.link.get().and_then(Option::as_ref)
    }

    /// Bounds every request by a wait's deadline and the time its last read may take.
    pub(crate) fn until(mut self, deadline: Instant) -> Cloud {
        self.until = Some(deadline + LAST_READ);
        self
    }

    fn within(&self, most: Duration) -> Duration {
        let left = |until: Instant| until.saturating_duration_since(Instant::now());
        self.until.map_or(most, |until| most.min(left(until)))
    }

    fn link(&self) -> Option<&Link> {
        let open = || Link::open(&self.url, &self.token, self.within(CONNECT));
        self.link.get_or_init(open).as_ref()
    }

    fn rest(&self) -> Result<Client> {
        if self.place == PlaceKind::Local {
            return Err(
                CliError::new("The sessions on this computer stopped answering. Run the command again.").into(),
            );
        }
        let within = self.within(ANSWER).max(Duration::from_millis(1));
        Ok(cli_client_with_timeout(&self.url, Some(&self.token), within))
    }

    /// The sessions, newest first.
    pub(super) fn list(&self, archived: bool, limit: usize) -> Result<Vec<Value>> {
        let mut listed = Vec::new();
        let mut cursor = None;
        while let Some(link) = self.link() {
            let filter = WatchSessionsArgs {
                archived: (!archived).then_some(false),
                ..WatchSessionsArgs::default()
            };
            let args = ListSessionsArgs {
                filter,
                cursor: cursor.take(),
                limit: None,
            };
            let Some(page) = read(link.call::<ListSessions>(&args, self.within(ANSWER)))? else {
                break;
            };
            let ours = |row: &&SessionRow| row.kind == SessionKind::Code && row.place.kind == self.place;
            listed.extend(page.rows.iter().filter(ours).map(|row| {
                let mut summary = summary_of_row(row);
                summary["status"] = json!(row_status(row));
                summary
            }));
            cursor = page.next;
            if cursor.is_none() || listed.len() >= limit {
                listed.truncate(limit);
                return Ok(listed);
            }
        }
        let answer = self.rest()?.get(agent_routes::CLOUD_SESSIONS).map_err(sessions_off)?;
        Ok(rest::rows(&answer)
            .iter()
            .filter(|session| session.location != Some(Location::Local))
            .take(limit)
            .map(summary_of_session)
            .collect())
    }

    /// The session as `show_session` gives one of the app's, with its last `count` turns.
    pub(crate) fn show(&mut self, id: &str, count: usize) -> Result<Value> {
        let facts = self.facts(id)?;
        self.read_tail(id, &facts, count)?;
        let turns = self
            .tail
            .as_ref()
            .map(|tail| shown_turns::collect(tail.events.iter().map(|(seq, event)| (*seq as i64, event))))
            .unwrap_or_default();
        let last = turns.last().map(|turn| turn.status);
        let ended = !matches!(last, None | Some("running" | "approval"));
        self.settling = ended && facts.working && facts.state == "running";
        let status = match facts.state.as_str() {
            "running" if !facts.asks.is_empty() => "approval",
            "running" => match last {
                // Its agent did not take the first message yet.
                None => "starting",
                Some("approval") => "approval",
                Some("running") => "running",
                Some(_) if facts.working => "running",
                Some(_) => "idle",
            },
            other => state_status(other),
        };
        let skip = turns.len().saturating_sub(count);
        let mut shown = facts.summary;
        shown["status"] = json!(status);
        shown["error"] = json!(facts.error);
        if !facts.asks.is_empty() {
            let events = self.tail.iter().flat_map(|tail| &tail.events).map(|(_, event)| event);
            shown["asks"] = with_inputs(facts.asks, events);
        }
        shown["turns"] = turns[skip..]
            .iter()
            .map(|turn| {
                json!({"prompt": turn.prompt, "answer": turn.answer, "status": turn.status, "error": turn.error})
            })
            .collect();
        Ok(shown)
    }

    fn facts(&self, id: &str) -> Result<Facts> {
        if let Some(link) = self.link() {
            let args = SessionArgs { session: id.to_owned() };
            if let Some(answer) =
                read(link.call::<GetSession>(&args, self.within(ANSWER))).map_err(|error| not_found(error, id))?
            {
                let row = &answer.row;
                return Ok(Facts {
                    summary: summary_of_row(row),
                    state: row.state.as_str().to_owned(),
                    working: row.busy || row.queued > 0,
                    asks: answer.prompts.iter().map(asked).collect(),
                    history: None,
                    error: None,
                });
            }
        }
        let answer = self
            .rest()?
            .get(&agent_routes::session(id))
            .map_err(|error| not_found(error, id))?;
        let session = rest::session_of(answer)?;
        Ok(Facts {
            summary: summary_of_session(&session),
            state: state_word(session.state).to_owned(),
            working: false,
            asks: Vec::new(),
            history: session.machine_id().map(str::to_owned).zip(session.thread_id.clone()),
            error: session.error,
        })
    }

    /// Reads what is new since the last read, then further back until `count` turns are there.
    fn read_tail(&mut self, id: &str, facts: &Facts, count: usize) -> Result<()> {
        let mut tail = match self.tail.take() {
            Some(tail) => tail,
            None => {
                let head = self.page(id, facts, 0, 1)?.head;
                Tail {
                    from: head,
                    to: head,
                    events: Vec::new(),
                }
            }
        };
        let read = self.fill(id, facts, &mut tail, count);
        self.tail = Some(tail);
        read
    }

    fn fill(&self, id: &str, facts: &Facts, tail: &mut Tail, count: usize) -> Result<()> {
        loop {
            let Page { events, head } = self.page(id, facts, tail.to, PAGE)?;
            let Some(last) = events.last().map(|(seq, _)| *seq) else {
                break;
            };
            tail.events
                .extend(events.into_iter().filter_map(|(seq, event)| Some((seq, event?))));
            tail.to = last;
            if last >= head {
                break;
            }
        }
        let prompts = |events: &[(u64, WbEvent)]| {
            let prompt = |event: &&(u64, WbEvent)| matches!(event.1, WbEvent::User { .. });
            events.iter().filter(prompt).count()
        };
        while tail.from > 0 && tail.to - tail.from < MOST_EVENTS && prompts(&tail.events) < count {
            let start = tail.from.saturating_sub(PAGE);
            let (mut at, mut older) = (start, Vec::new());
            // A page of large events is shorter than it could be.
            while at < tail.from {
                let events = self.page(id, facts, at, tail.from - at)?.events;
                let Some(last) = events.last().map(|(seq, _)| *seq) else {
                    break;
                };
                let before = events.into_iter().filter(|(seq, _)| *seq <= tail.from);
                older.extend(before.filter_map(|(seq, event)| Some((seq, event?))));
                at = last;
            }
            older.append(&mut tail.events);
            tail.events = older;
            tail.from = start;
        }
        Ok(())
    }

    /// The stored events after `after`, at most `limit`.
    fn page(&self, id: &str, facts: &Facts, after: u64, limit: u64) -> Result<Page> {
        let Some((machine, thread)) = &facts.history else {
            let Some(link) = self.link() else {
                return Ok(Page::default());
            };
            let args = ListSessionEventsArgs {
                session: id.to_owned(),
                after: Seq(after),
                limit: u32::try_from(limit).ok(),
                ..ListSessionEventsArgs::default()
            };
            let page = link.call::<ListSessionEvents>(&args, self.within(ANSWER));
            let page = page.map_err(|error| refused(&error))?;
            let event = |body| match body {
                EventBody::Known(event) => Some(*event),
                EventBody::Omitted { .. } | EventBody::Unknown(_) => None,
            };
            let events = page.events.into_iter();
            return Ok(Page {
                events: events.map(|stored| (stored.seq.0, event(stored.event))).collect(),
                head: page.head.0,
            });
        };
        let path = agent_routes::cloud_history_events(machine, thread);
        let answer = match self.rest()?.get(&format!("{path}?after={after}&limit={limit}")) {
            Ok(answer) => answer,
            // Gateway has no event of this thread yet.
            Err(Error::Core(error)) if error.status == 404 => return Ok(Page::default()),
            Err(error) => return Err(error),
        };
        if answer["enabled"] == false {
            return Err(CliError::new(
                "This Gateway keeps no history of cloud sessions, so their turns cannot be read.",
            )
            .into());
        }
        let mut events: Vec<(u64, Option<WbEvent>)> = answer["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|event| {
                let body = event["body"].as_str();
                Some((
                    event["seq"].as_u64()?,
                    body.and_then(|body| serde_json::from_str(body).ok()),
                ))
            })
            .collect();
        events.sort_by_key(|(seq, _)| *seq);
        let head = answer["lastSeq"].as_u64().unwrap_or(after);
        Ok(Page { events, head })
    }

    /// Waits up to `pause`, or until something happens in the session that can end a wait.
    pub(crate) fn pause(&mut self, id: &str, pause: Duration) {
        let pause = if self.settling { pause.min(SETTLE) } else { pause };
        let started = Instant::now();
        let after = Seq(self.tail.as_ref().map_or(0, |tail| tail.to));
        if let Some(Some(link)) = self.link.get_mut() {
            let watch = link
                .watch
                .get_or_insert_with(|| Some(link.core.watch_session(id, after)));
            if let Some(events) = watch {
                let news = async {
                    loop {
                        match events.next().await {
                            None | Some(WatchItem::Ended(_)) => return News::Over,
                            Some(WatchItem::Restarted(_)) => return News::Restarted,
                            Some(WatchItem::Push(SessionPush::Events(page))) if page.events.iter().any(matters) => {
                                return News::Look;
                            }
                            Some(WatchItem::Started { .. } | WatchItem::Push(_)) => {}
                        }
                    }
                };
                match link.runtime.block_on(async { tokio::time::timeout(pause, news).await }) {
                    Err(_) | Ok(News::Look) => return,
                    Ok(News::Restarted) => {
                        self.tail = None;
                        return;
                    }
                    Ok(News::Over) => *watch = None,
                }
            }
        }
        std::thread::sleep(pause.saturating_sub(started.elapsed()));
    }

    fn send(&self, id: &str, text: &str) -> Result<()> {
        let mut body = json!({"text": text});
        if let Some(dir) = &self.redaction {
            body = crate::host_redaction::redact(dir, body).map_err(CliError::new)?;
        }
        if let Some(link) = self.link() {
            let args = SendSessionMessageArgs {
                session: id.to_owned(),
                text: body["text"].as_str().unwrap_or_default().to_owned(),
                attachments: Vec::new(),
                turn: None,
                team: None,
                web_search: None,
                idempotency_key: Core::new_key(),
            };
            if changed(link.call::<SendSessionMessage>(&args, ANSWER))
                .map_err(|error| not_found(error, id))?
                .is_some()
            {
                return Ok(());
            }
        }
        self.rest()?
            .post(&agent_routes::session_messages(id), body)
            .map(drop)
            .map_err(|error| not_found(error, id))
    }

    /// Answers what the session asks: the prompt `request`, else the only open one. Gives the prompt back.
    fn answer(&self, id: &str, allow: bool, message: Option<String>, request: Option<&str>) -> Result<Value> {
        let link = self.link().ok_or_else(|| {
            CliError::hint(
                "This Gateway cannot take an answer from the command line. Nothing was answered.",
                "Open the session in Nexus to answer it.",
            )
        })?;
        let open = changed(link.call::<GetSession>(&SessionArgs { session: id.to_owned() }, ANSWER))
            .map_err(|error| not_found(error, id))?
            .map(|answer| answer.prompts)
            .unwrap_or_default();
        // With two open, the person says which: they may have seen only one of them.
        let prompt = match (request, open.as_slice()) {
            (Some(request), open) => open.iter().find(|prompt| prompt.request_id == request),
            (None, [prompt]) => Some(prompt),
            (None, []) => None,
            (None, _) => {
                return Err(CliError::hint(
                    format!("Session {id} asks {} things. Nothing was answered.", open.len()),
                    format!("Name one with --request; nexus sessions show {id} --json lists them."),
                )
                .into());
            }
        };
        let prompt = prompt.ok_or_else(|| CliError::new(format!("Session {id} does not ask that now.")))?;
        if allow && prompt.kind != PromptKind::Approval {
            return Err(CliError::hint(
                format!(
                    "Session {id} asks a question, which yes does not answer: {}",
                    prompt.summary
                ),
                format!("Give your words with a no: nexus sessions answer {id} no \"<your answer>\""),
            )
            .into());
        }
        let args = AnswerSessionPromptArgs {
            session: id.to_owned(),
            request_id: prompt.request_id.clone(),
            decision: if allow { Decision::Allow } else { Decision::Deny },
            message,
            answers: None,
            idempotency_key: Core::new_key(),
        };
        changed(link.call::<AnswerSessionPrompt>(&args, ANSWER))?
            .ok_or_else(|| CliError::new("This server cannot take an answer. Nothing was answered."))?;
        Ok(asked(prompt))
    }

    /// Stops the running turn; the session stays open. REST can only end the whole session, which is not what `stop`
    /// means, so there is no other way.
    fn stop_turn(&self, id: &str) -> Result<()> {
        if let Some(link) = self.link() {
            let args = SessionCommandArgs {
                session: id.to_owned(),
                idempotency_key: Core::new_key(),
            };
            if changed(link.call::<InterruptSession>(&args, ANSWER))
                .map_err(|error| not_found(error, id))?
                .is_some()
            {
                return Ok(());
            }
        }
        self.rest()?;
        Err(CliError::hint(
            "This Gateway cannot stop one turn of a cloud session. Nothing was stopped.",
            "Open the session in Nexus to stop it.",
        )
        .into())
    }
}
