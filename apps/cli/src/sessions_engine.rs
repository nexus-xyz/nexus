//! `nexus sessions` on a computer with no desktop app: the CLI runs the engine itself. It is the engine the desktop app
//! runs (`nexus-host`'s `local` mode), started from this binary, detached, in a folder of its own beside the CLI's
//! config. So it never opens the desktop app's sessions, and an app installed later never waits for it.
//!
//! - With the desktop app on this computer, the same commands reach the app's engine instead, as another program that the
//!   app lets in ([`super::app`]). With only the older app installed or answering, nothing here runs.
//! - `start` starts the engine. The other commands reach it once it has run here before; until then they answer as they
//!   always did.
//! - The sessions go over the core protocol's version 2 ([`Cloud::on_engine`]). It has no operation yet to sign the
//!   engine in, to add a project, or to read a session's worktree and pull requests, so those go over version 1, on a
//!   connection that closes before the command.
//! - Each command hands the engine this CLI's sign-in, as the app does, so another login moves the engine with it.
//!   `nexus auth logout` stops the engine.
//! - Where the organization keeps nothing on this computer (`nexus_host::keeps_nothing`), `start` is refused, because the
//!   engine saves its sessions on disk. The other commands still reach the sessions already saved.
//! - The engine stops by itself when nothing runs (`nexus_host::lifetime`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nexus_client::account;
use nexus_protocol::args::{ListProjectsArgs, UpdateSessionArgs};
use nexus_protocol::ops::{CreateSession, ListProjects, UpdateSession};
use nexus_protocol::rows::SessionRow;
use nexus_protocol::start::{CreateSessionArgs, StartIntent};
use nexus_protocol_client::Client as Core;
#[cfg(not(unix))]
use nexus_protocol_client::transport::TokioTransport;
#[cfg(unix)]
use nexus_protocol_client::transport::UnixTransport;
use nexus_remote::client::{self, Connection, Pushed};
use nexus_remote::local::{LocalService, SocketAccess};
use nexus_workbench::event::{Project, ThreadSummary};
use nexus_workbench::lease::RESERVE_CALL;
use nexus_workbench::project_lookup::find_project;
use nexus_workbench::pull_owner::{holders, pull_key};
use nexus_workbench::session_name;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::cloud::{Link, changed, on_one, row_status, summary_of_row};
use super::{
    Cloud, ID_PREFIX, NAME_USAGE, SESSION_NOT_FOUND, SESSION_TITLE_AMBIGUOUS, START_USAGE, TITLE_LIMIT, in_session,
    names_pull, new_name, number, print_list, project_of, start_prompt,
};
use crate::Context;
use crate::args::Args;
use crate::cli::cli_client;
use crate::config::Config;
use crate::error::{CliError, Error, Result, usage};
use crate::json::{pretty, s};
use crate::style::Style;

/// The hidden command that is the engine.
const SERVE: &str = "__engine";
/// How long the engine may take to answer, once it listens.
const CONNECT: Duration = Duration::from_secs(10);
/// How long a start may take: it makes a worktree, and starts the agent.
const START: Duration = Duration::from_secs(120);
/// How long a read or another change may take.
const ANSWER: Duration = Duration::from_secs(30);
const LIST_LIMIT: u64 = 50;

/// Runs the engine when `argv` asks for it, until it stops, or an agent of that engine in the Windows sandbox. None: an
/// ordinary command.
pub fn serve(argv: &[String]) -> Option<i32> {
    if let Some(code) = nexus_host::agent_sandbox::launcher() {
        return Some(code);
    }
    let (first, flags) = argv.split_first()?;
    (first == SERVE).then(|| nexus_host::local::main(flags))
}

/// Runs a command on this computer's own engine. None: the desktop app answers it.
pub fn engine_command(
    words: &[String],
    ctx: &Context,
    config: &Config,
    args: &Args,
    json: bool,
    style: &Style,
) -> Result<Option<i32>> {
    let action = words.first().map_or("list", String::as_str);
    let named = words.get(1).filter(|word| !word.is_empty());
    // With the app on this computer, its engine has the sessions ([`super::app`]). Run in a session, only reads go.
    let app = super::app::data(ctx).is_some();
    let changes = matches!(action, "start" | "name" | "send" | "answer" | "stop");
    if app && changes && in_session(ctx) {
        return Err(CliError::new("This action needs a person outside the session.").into());
    }
    let engine_has = |start| app || ours(ctx, start);
    match (action, named) {
        ("start", _) if engine_has(true) => start(words, ctx, config, args, json, style).map(Some),
        ("list", _) if engine_has(false) => list(ctx, config, args, json, style).map(Some),
        ("name", Some(word)) if engine_has(false) => name(words, word, ctx, config, args, json).map(Some),
        ("show" | "wait" | "send" | "answer" | "stop", Some(word)) if engine_has(false) => {
            on_one(words, ctx, args, json, style, || open_one(ctx, config, word))
        }
        _ => Ok(None),
    }
}

/// Stops the engine: its sign-in is gone. One that does not stop in time only loses its Gateway calls, so it is left.
pub fn sign_out(ctx: &Context) {
    let stopped = engine(ctx).and_then(|engine| run(async { engine.stop_for_sign_out().await.map_err(failed) }));
    if let Err(error) = stopped {
        ctx.io.err(&super::message_of(&error));
    }
}

#[cfg(unix)]
fn app_answers(ctx: &Context) -> bool {
    super::socket(ctx).is_some_and(|path| std::os::unix::net::UnixStream::connect(path).is_ok())
}

/// The app has no socket on Windows.
#[cfg(not(unix))]
fn app_answers(_: &Context) -> bool {
    false
}

/// Whether this computer has no desktop app for the sessions, and the CLI's engine has them, or may `start` them.
fn ours(ctx: &Context, start: bool) -> bool {
    let app = ctx.var("NEXUS_DESKTOP_SOCKET").is_some_and(|path| !path.is_empty())
        || app_answers(ctx)
        || crate::recordings::desktop_binary(ctx).is_some();
    if app {
        return false;
    }
    let Ok(engine) = engine(ctx) else {
        return false;
    };
    // An engine started in a session would keep that session's environment.
    start || (engine.data.join("workbench.sqlite3").exists() && (engine.is_running() || !in_session(ctx)))
}

fn engine(ctx: &Context) -> Result<LocalService> {
    let program = ctx.exe_path.clone();
    let data = crate::session_log::dir(ctx).join("engine");
    Ok(LocalService {
        program: program.ok_or_else(|| CliError::new("Could not find the nexus program to run sessions with."))?,
        command: vec![SERVE.into()],
        socket: data.join("run").join("engine.sock"),
        data,
        protected_credentials: None,
        worktrees: None,
        reviews: None,
        idle_exit: nexus_host::local::IDLE_EXIT,
        app_program: None,
        env: Vec::new(),
        version: None,
        sign_in: Arc::new(|| None),
    })
}

/// Runs `work` to its end: the CLI is not async.
fn run<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let runtime = runtime.map_err(|error| CliError::new(error.to_string()))?;
    runtime.block_on(work)
}

fn failed(error: String) -> Error {
    CliError::new(error).into()
}

/// A connection to the engine on version 1, for what version 2 lacks.
struct Version1 {
    connection: Connection,
    /// Where the engine listens, and its token.
    access: SocketAccess,
    version: String,
    /// The connection ends when nothing takes its pushes.
    _pushes: tokio::sync::mpsc::UnboundedReceiver<Pushed>,
}

/// The engine over version 1, and the version it is.
async fn version_1(engine: &LocalService) -> Result<Version1> {
    let access = engine.start_and_locate().await.map_err(failed)?;
    let unreachable = |error: String| CliError::new(format!("Could not reach the sessions engine: {error}"));
    let stream = access.connect().await.map_err(|error| unreachable(error.to_string()))?;
    let opened = client::open(stream, &access.token, None).await;
    let (connection, info, pushes) = opened.map_err(|error| unreachable(error.to_string()))?;
    Ok(Version1 {
        connection,
        access,
        version: info.version,
        _pushes: pushes,
    })
}

async fn ask(connection: &Connection, call: &str, args: Value) -> Result<Value> {
    let answer = connection.call(call, args).await;
    answer.map_err(|error| CliError::new(error.to_string()).into())
}

/// The engine's sign-in, as the app hands it over: this CLI's, in the organization Gateway names for it.
fn sign_in(config: &Config) -> Result<Value> {
    let Some(key) = config.api_key.as_deref() else {
        return Err(CliError::hint(
            "You are not logged in.",
            format!("Run `nexus auth login --url {}`.", config.url),
        )
        .into());
    };
    let answer = cli_client(&config.url, Some(key)).get(account::TENANT)?;
    let tenant = &answer["tenant"];
    let named = |name| s(tenant, name).filter(|text| !text.is_empty());
    let Some(org) = named("slug").or_else(|| named("id")) else {
        return Err(CliError::new("Gateway named no organization for this login.").into());
    };
    let gateway = config.url.trim_end_matches('/');
    Ok(json!({"gateway": gateway, "token": key, "scope": format!("{gateway}|{org}")}))
}

/// The engine and its answer to `first`: a version 1 call and its arguments. The app's, as it runs, else this CLI's own,
/// started, up to date and signed in.
fn open<T: DeserializeOwned>(ctx: &Context, config: &Config, first: (&str, Value)) -> Result<(Link, T)> {
    if let Some(data) = super::app::data(ctx) {
        return open_app(&data, first);
    }
    let engine = engine(ctx)?;
    let sign_in = sign_in(config)?;
    let (access, answer) = run(async {
        let mut opened = version_1(&engine).await?;
        // Left over from another version of the CLI: replaced, unless something runs in it.
        let old = opened.version != nexus_host::VERSION;
        if old
            && opened
                .connection
                .call(RESERVE_CALL, json!({"for": "update"}))
                .await
                .is_ok()
        {
            opened.connection.close();
            engine.stop().await.map_err(failed)?;
            opened = version_1(&engine).await?;
        }
        let connection = &opened.connection;
        ask(connection, "host_sign_in", sign_in).await?;
        let answer = ask(connection, first.0, first.1).await?;
        connection.close();
        Ok((opened.access, answer))
    })?;
    let silent = || {
        CliError::hint(
            "The sessions engine did not answer.",
            format!("See {}.", engine.log().display()),
        )
    };
    linked(&access, answer, silent)
}

/// The app's engine in `data`, as it runs, and its answer to `first`. Nothing signs it in, and nothing replaces it.
fn open_app<T: DeserializeOwned>(data: &std::path::Path, first: (&str, Value)) -> Result<(Link, T)> {
    let access = super::app::access(data)?;
    let answer = run(async {
        let stream = access.connect().await.map_err(|_| super::app::closed())?;
        let opened = client::open(stream, &access.token, None).await;
        let (connection, _, _pushes) = opened.map_err(|_| super::app::closed())?;
        let answer = ask(&connection, first.0, first.1).await;
        connection.close();
        answer
    })?;
    linked(&access, answer, || CliError::new("Nexus for desktop did not answer."))
}

/// The version 2 connection to the engine at `access`, and `answer` as `T`.
fn linked<T: DeserializeOwned>(
    access: &SocketAccess,
    answer: Value,
    silent: impl FnOnce() -> CliError,
) -> Result<(Link, T)> {
    #[cfg(unix)]
    let transport = UnixTransport::new(&access.socket);
    #[cfg(not(unix))]
    let transport = TokioTransport::new(format!("ws://127.0.0.1:{}/", access.port)).map_err(failed)?;
    let link = Link::over(transport, &access.token, CONNECT).ok_or_else(silent)?;
    let answer = serde_json::from_value(answer);
    let answer =
        answer.map_err(|error| CliError::new(format!("Could not read the sessions engine's answer: {error}")))?;
    Ok((link, answer))
}

/// Every session as the engine stores it, with the worktree and the pull requests that version 2's rows leave out.
fn threads() -> (&'static str, Value) {
    ("wb_threads", json!({}))
}

/// The engine's sessions, and the id of the one `word` names.
fn open_one(ctx: &Context, config: &Config, word: &str) -> Result<(Cloud, String)> {
    let (link, threads) = open::<Vec<ThreadSummary>>(ctx, config, threads())?;
    let sessions = Cloud::on_engine(link);
    let id = if names_pull(word) {
        let held = pull_key(word).map(|key| holders(&threads, &key)).unwrap_or_default();
        let owner = held.into_iter().next().map(|(thread, _)| thread.id);
        owner.ok_or_else(|| CliError::new(format!("No session holds {word}.")).with_code(SESSION_NOT_FOUND))?
    } else {
        find(&sessions, word)?
    };
    Ok((sessions, id))
}

fn has_name(session: &Value, name: &str) -> bool {
    s(session, "name").is_some_and(|own| own.eq_ignore_ascii_case(name))
}

/// The session `word` names: its id, else its name in any case, else its exact title.
fn find(sessions: &Cloud, word: &str) -> Result<String> {
    if word.starts_with(ID_PREFIX) {
        return Ok(word.to_owned());
    }
    let listed = sessions.list(true, TITLE_LIMIT as usize)?;
    let named = listed.iter().find(|session| has_name(session, word));
    if let Some(id) = named.and_then(|session| s(session, "id")) {
        return Ok(id.to_owned());
    }
    let titled = listed.iter().filter(|session| session["title"] == word);
    let ids: Vec<&str> = titled.filter_map(|session| s(session, "id")).collect();
    match ids.as_slice() {
        [id] => Ok((*id).to_owned()),
        [] => Err(CliError::new(format!("No session {word}."))
            .with_code(SESSION_NOT_FOUND)
            .into()),
        _ => Err(CliError::new(format!(
            "{} sessions are titled “{word}”: {}. Name one by its id.",
            ids.len(),
            ids.join(", ")
        ))
        .with_code(SESSION_TITLE_AMBIGUOUS)
        .into()),
    }
}

/// What `--project` needs of `wb_overview`: the projects with their folders, and the sessions.
#[derive(Deserialize)]
struct Overview {
    projects: Vec<Project>,
    threads: Vec<ThreadSummary>,
}

fn list(ctx: &Context, config: &Config, args: &Args, json: bool, style: &Style) -> Result<i32> {
    const USAGE: &str = "nexus sessions list [--project P] [--archived] [--limit N] [--pr <url|owner/repo#N>] [--json]";
    for flag in ["project", "pr"] {
        if args.has(flag) || (args.flags.contains_key(flag) && args.flag_set(flag).is_none()) {
            return usage(format!("--{flag} needs a value."), Some(USAGE));
        }
    }
    let limit = number(args, "limit")?.unwrap_or(LIST_LIMIT).clamp(1, TITLE_LIMIT) as usize;
    let pull = args.flag_set("pr");
    let key = match pull {
        Some(text) => match pull_key(text) {
            Some(key) => Some(key),
            None => {
                return usage(
                    format!("{text} names no pull request: give its link or owner/repo#N."),
                    Some(USAGE),
                );
            }
        },
        None => None,
    };
    let (link, project, threads) = match args.flag_set("project") {
        Some(word) => {
            let (link, all) = open::<Overview>(ctx, config, ("wb_overview", json!({})))?;
            let project = find_project(&all.projects, &project_of(ctx, word)).map_err(|refusal| {
                CliError::new(refusal.replace("Add its folder in the app first.", "Start a session in it first."))
            })?;
            (link, Some(project.id.clone()), all.threads)
        }
        None => {
            let (link, threads) = open(ctx, config, threads())?;
            (link, None, threads)
        }
    };
    let projects = changed(link.call::<ListProjects>(&ListProjectsArgs::default(), ANSWER))?;
    let names: HashMap<String, String> = projects
        .into_iter()
        .flat_map(|answer| answer.projects)
        .map(|project| (project.id, project.name))
        .collect();
    // A filter sees every session, and the limit is for what it leaves. A pull request's archived holders count too.
    let filtered = project.is_some() || key.is_some();
    let read = if filtered { usize::MAX } else { limit };
    let mut sessions = Cloud::on_engine(link).list(args.has("archived") || key.is_some(), read)?;
    if let Some(project) = &project {
        // The row of a session with no project names none, and the store has its folder as a project.
        let in_it = threads.iter().filter(|thread| thread.project_id == *project);
        let in_it: HashSet<&str> = in_it.map(|thread| thread.id.as_str()).collect();
        sessions.retain(|session| s(session, "id").is_some_and(|id| in_it.contains(id)));
    }
    if let Some(key) = &key {
        let mut rows: HashMap<String, Value> = sessions
            .into_iter()
            .filter_map(|session| Some((s(&session, "id")?.to_owned(), session)))
            .collect();
        sessions = holders(&threads, key)
            .into_iter()
            .filter_map(|(thread, role)| {
                let mut session = rows.remove(&thread.id)?;
                session["pullRole"] = json!(role.as_str());
                Some(session)
            })
            .collect();
    }
    sessions.truncate(limit);
    let threads: HashMap<&str, &ThreadSummary> = threads.iter().map(|thread| (thread.id.as_str(), thread)).collect();
    for session in &mut sessions {
        if let Some(name) = s(&session["project"], "id").and_then(|id| names.get(id)) {
            session["project"]["name"] = json!(name);
        }
        let Some(thread) = s(session, "id").and_then(|id| threads.get(id)) else {
            continue;
        };
        session["worktree"] = json!(
            thread
                .worktree
                .as_ref()
                .map(|tree| json!({"path": tree.path, "branch": tree.branch, "base": tree.base}))
        );
        session["pullRequests"] = json!(thread.pulls());
        session["createdPullRequests"] = json!(thread.created_pulls());
    }
    if json {
        ctx.io.out(&pretty(&json!({"sessions": sessions})));
    } else if !sessions.is_empty() {
        print_list(ctx, style, &sessions);
    } else if let Some(pull) = pull {
        ctx.io.out(&format!("No session holds {pull}."));
    } else {
        ctx.io.out("No Code sessions on this computer.");
    }
    Ok(0)
}

/// Gives the session `id` the name `name`; empty takes its name away. None: this engine keeps no names.
fn rename(link: &Link, id: &str, name: &str) -> Result<Option<SessionRow>> {
    let args = UpdateSessionArgs {
        session: id.to_owned(),
        title: None,
        archived: None,
        pinned: None,
        settled: None,
        snoozed_until: None,
        continue_at_reset: None,
        name: Some(name.to_owned()),
        idempotency_key: Core::new_key(),
    };
    let answer = changed(link.call::<UpdateSession>(&args, ANSWER))?;
    Ok(answer.map(|answer| answer.row).filter(|row| row.name.is_some()))
}

fn name(words: &[String], word: &str, ctx: &Context, config: &Config, args: &Args, json: bool) -> Result<i32> {
    let name = new_name(words, args)?;
    if !name.is_empty()
        && let Err(refusal) = session_name::check(&name)
    {
        return usage(refusal, Some(NAME_USAGE));
    }
    let (sessions, id) = open_one(ctx, config, word)?;
    let Some(link) = sessions.engine_link() else {
        return Err(CliError::new("The sessions engine did not answer.").into());
    };
    let Some(row) = rename(link, &id, &name)? else {
        return Err(CliError::new("The sessions engine keeps no names. Nothing was changed.").into());
    };
    if json {
        let mut summary = summary_of_row(&row);
        summary["status"] = json!(row_status(&row));
        ctx.io.out(&pretty(&summary));
    } else if name.is_empty() {
        ctx.io.out(&format!("{id} has no name now."));
    } else {
        ctx.io.out(&format!("{id} is named {name}."));
    }
    Ok(0)
}

fn start(words: &[String], ctx: &Context, config: &Config, args: &Args, json: bool, style: &Style) -> Result<i32> {
    let text = start_prompt(ctx, words, args)?;
    let name = args.flag_set("name");
    if let Some(name) = name
        && let Err(refusal) = session_name::check(name)
    {
        return usage(refusal, Some(START_USAGE));
    }
    let project = project_of(ctx, args.flag_set("project").unwrap_or("."));
    if !std::path::Path::new(&project).is_dir() {
        return usage("Give --project a folder on this computer.", Some(START_USAGE));
    }
    // The engine refuses it too. Asked here first, so no engine starts, and its folder is not made.
    if let Some(refusal) = nexus_host::keeps_nothing::refusal() {
        return Err(CliError::new(refusal).into());
    }
    let (link, project) = open::<Project>(ctx, config, ("wb_project_add", json!({"path": project})))?;
    let sessions = Cloud::on_engine(link);
    // Before the start: a session with a taken name would run without it.
    if let Some(name) = name
        && let Some(holder) = sessions
            .list(true, usize::MAX)?
            .iter()
            .find(|session| has_name(session, name))
    {
        let holder = s(holder, "id").unwrap_or_default();
        return Err(CliError::new(session_name::taken(name, holder)).into());
    }
    let Some(link) = sessions.engine_link() else {
        return Err(CliError::new("The sessions engine did not answer. Nothing was started.").into());
    };
    let picked = |flag| args.flag_set(flag).map(str::to_owned);
    let intent = StartIntent {
        project: Some(project.id),
        text,
        place: None,
        agent: picked("agent"),
        model: picked("model"),
        effort: None,
        mode: picked("mode"),
        provider: None,
        plan_account: None,
        worktree: (args.has("worktree") || args.has("folder")).then(|| args.has("worktree")),
        base: None,
        branch: None,
        branch_prefix: None,
        review: None,
        attachments: Vec::new(),
    };
    let start = CreateSessionArgs {
        intent,
        account: None,
        notes: None,
        idempotency_key: Core::new_key(),
    };
    let Some(started) = changed(link.call::<CreateSession>(&start, START))? else {
        return Err(CliError::new("The sessions engine cannot start a session. Nothing was started.").into());
    };
    let mut row = started.row;
    if let Some(name) = name {
        let id = row.id.clone();
        let unnamed = |why: String| CliError::new(format!("Started {id}, but without the name {name}: {why}"));
        row = rename(link, &id, name)
            .map_err(|error| unnamed(super::message_of(&error)))?
            .ok_or_else(|| unnamed("the sessions engine keeps no names.".into()))?;
    }
    let mut summary = summary_of_row(&row);
    summary["status"] = json!(row_status(&row));
    if json {
        ctx.io.out(&pretty(&summary));
        return Ok(0);
    }
    let id = &row.id;
    ctx.io
        .out(&format!("Started {id}: {}", s(&summary, "title").unwrap_or_default()));
    ctx.io.out(&style.dim(&format!("nexus sessions show {id}")));
    Ok(0)
}
