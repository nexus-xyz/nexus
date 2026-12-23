//! `nexus sessions` on a computer with no desktop app: the CLI runs the engine itself. It is the engine the desktop app
//! runs (`nexus-host`'s `local` mode), started from this binary, detached, in a folder of its own beside the CLI's
//! config. So it never opens the desktop app's sessions, and an app installed later never waits for it.
//!
//! - With the desktop app installed or answering, nothing here runs: the app has the sessions.
//! - `start` starts the engine. The other commands reach it once it has run here before; until then they answer as they
//!   always did.
//! - The sessions go over the core protocol's version 2 ([`Cloud::on_engine`]). It has no operation yet to sign the
//!   engine in or to add a project, so those two go over version 1, on a connection that closes before the command.
//! - Each command hands the engine this CLI's sign-in, as the app does, so another login moves the engine with it.
//!   `nexus auth logout` stops the engine.
//! - The engine stops by itself when nothing runs (`nexus_host::lifetime`).

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Duration;

use nexus_client::account;
use nexus_protocol::ops::CreateSession;
use nexus_protocol::start::{CreateSessionArgs, StartIntent};
use nexus_protocol_client::Client as Core;
use nexus_protocol_client::transport::UnixTransport;
use nexus_remote::client::{self, Connection, Pushed};
use nexus_remote::local::LocalService;
use nexus_workbench::lease::RESERVE_CALL;
use serde_json::{Value, json};

use super::cloud::{Link, changed, on_one, row_status, summary_of_row};
use super::{
    Cloud, ID_PREFIX, SESSION_NOT_FOUND, SESSION_TITLE_AMBIGUOUS, START_USAGE, TITLE_LIMIT, in_session, number,
    print_list, project_of, socket, start_prompt,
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
const LIST_LIMIT: u64 = 50;

/// Runs the engine when `argv` asks for it, until it stops. None: an ordinary command.
pub fn serve(argv: &[String]) -> Option<i32> {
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
    match (action, named) {
        ("start", _) if ours(ctx, true) => start(words, ctx, config, args, json, style).map(Some),
        ("list", _) if ours(ctx, false) => list(ctx, config, args, json, style).map(Some),
        ("show" | "wait" | "send" | "stop", Some(word)) if ours(ctx, false) => {
            on_one(words, ctx, args, json, style, || {
                let sessions = Cloud::on_engine(open(ctx, config, None)?.0);
                let id = find(&sessions, word)?;
                Ok((sessions, id))
            })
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

/// Whether this computer has no desktop app for the sessions, and the CLI's engine has them, or may `start` them.
fn ours(ctx: &Context, start: bool) -> bool {
    let app = ctx.var("NEXUS_DESKTOP_SOCKET").is_some_and(|path| !path.is_empty())
        || socket(ctx).is_some_and(|path| UnixStream::connect(path).is_ok())
        || crate::recordings::desktop_binary(ctx).is_some();
    if app {
        return false;
    }
    let Ok(engine) = engine(ctx) else {
        return false;
    };
    // An engine started in a session would keep that session's environment.
    start || (engine.data.join("workbench.sqlite3").exists() && (engine.running().is_some() || !in_session(ctx)))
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

fn token(engine: &LocalService) -> Result<String> {
    let text = std::fs::read_to_string(engine.data.join("token"));
    let text = text.map_err(|error| CliError::new(format!("Could not read the sessions engine's token: {error}")))?;
    Ok(text.trim().to_owned())
}

/// A connection to the engine on version 1, which has what version 2 lacks: its sign-in and its projects.
struct Version1 {
    connection: Connection,
    version: String,
    /// The connection ends when nothing takes its pushes.
    _pushes: tokio::sync::mpsc::UnboundedReceiver<Pushed>,
}

/// The engine over version 1, and the version it is.
async fn version_1(engine: &LocalService) -> Result<Version1> {
    engine.start().await.map_err(failed)?;
    let unreachable = |error: String| CliError::new(format!("Could not reach the sessions engine: {error}"));
    let stream = tokio::net::UnixStream::connect(&engine.socket).await;
    let stream = stream.map_err(|error| unreachable(error.to_string()))?;
    let opened = client::open(Box::new(stream), &token(engine)?, None).await;
    let (connection, info, pushes) = opened.map_err(|error| unreachable(error.to_string()))?;
    Ok(Version1 {
        connection,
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

/// The engine, started, up to date and signed in, and the id of the project in the folder `project`.
fn open(ctx: &Context, config: &Config, project: Option<&str>) -> Result<(Link, Option<String>)> {
    let engine = engine(ctx)?;
    let sign_in = sign_in(config)?;
    let project = run(async {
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
        let project = match project {
            Some(path) => s(&ask(connection, "wb_project_add", json!({"path": path})).await?, "id").map(str::to_owned),
            None => None,
        };
        connection.close();
        Ok(project)
    })?;
    let link = Link::over(UnixTransport::new(&engine.socket), &token(&engine)?, CONNECT);
    let link = link.ok_or_else(|| {
        CliError::hint(
            "The sessions engine did not answer.",
            format!("See {}.", engine.log().display()),
        )
    })?;
    Ok((link, project))
}

/// The session `word` names: its id, else its name in any case, else its exact title.
fn find(sessions: &Cloud, word: &str) -> Result<String> {
    if word.starts_with(ID_PREFIX) {
        return Ok(word.to_owned());
    }
    let listed = sessions.list(true, TITLE_LIMIT as usize)?;
    let named = |session: &&Value| s(session, "name").is_some_and(|name| name.eq_ignore_ascii_case(word));
    if let Some(id) = listed.iter().find(named).and_then(|session| s(session, "id")) {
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

/// Refuses flags whose work only the desktop app does.
fn app_only(args: &Args, flags: &[&str], usage_line: &str) -> Result<()> {
    match flags
        .iter()
        .find(|flag| args.flags.contains_key(**flag) || args.has(flag))
    {
        Some(flag) => usage(
            format!("--{flag} needs Nexus for desktop, which is not on this computer."),
            Some(usage_line),
        ),
        None => Ok(()),
    }
}

fn list(ctx: &Context, config: &Config, args: &Args, json: bool, style: &Style) -> Result<i32> {
    app_only(
        args,
        &["project", "pr"],
        "nexus sessions list [--archived] [--limit N] [--json]",
    )?;
    let limit = number(args, "limit")?.unwrap_or(LIST_LIMIT).clamp(1, TITLE_LIMIT) as usize;
    let sessions = Cloud::on_engine(open(ctx, config, None)?.0).list(args.has("archived"), limit)?;
    if json {
        ctx.io.out(&pretty(&json!({"sessions": sessions})));
    } else if sessions.is_empty() {
        ctx.io.out("No Code sessions on this computer.");
    } else {
        print_list(ctx, style, &sessions);
    }
    Ok(0)
}

fn start(words: &[String], ctx: &Context, config: &Config, args: &Args, json: bool, style: &Style) -> Result<i32> {
    let text = start_prompt(ctx, words, args)?;
    app_only(args, &["name"], START_USAGE)?;
    let project = project_of(ctx, args.flag_set("project").unwrap_or("."));
    if !std::path::Path::new(&project).is_dir() {
        return usage("Give --project a folder on this computer.", Some(START_USAGE));
    }
    let (link, project) = open(ctx, config, Some(&project))?;
    let picked = |flag| args.flag_set(flag).map(str::to_owned);
    let intent = StartIntent {
        project: project.ok_or_else(|| CliError::new("The sessions engine did not take the project."))?,
        text,
        place: None,
        agent: picked("agent"),
        model: picked("model"),
        effort: None,
        mode: picked("mode"),
        provider: None,
        worktree: (args.has("worktree") || args.has("folder")).then(|| args.has("worktree")),
        base: None,
        branch: None,
        review: None,
        attachments: Vec::new(),
    };
    let start = CreateSessionArgs {
        intent,
        account: None,
        idempotency_key: Core::new_key(),
    };
    let Some(started) = changed(link.call::<CreateSession>(&start, START))? else {
        return Err(CliError::new("The sessions engine cannot start a session. Nothing was started.").into());
    };
    let mut summary = summary_of_row(&started.row);
    summary["status"] = json!(row_status(&started.row));
    if json {
        ctx.io.out(&pretty(&summary));
        return Ok(0);
    }
    let id = &started.row.id;
    ctx.io
        .out(&format!("Started {id}: {}", s(&summary, "title").unwrap_or_default()));
    ctx.io.out(&style.dim(&format!("nexus sessions show {id}")));
    Ok(0)
}
