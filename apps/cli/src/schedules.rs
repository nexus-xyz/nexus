//! `nexus schedules`: Nexus for desktop's scheduled sessions (Settings › Projects and worktrees › Schedules), from a
//! terminal or a script. Not `nexus routines`, which are Gateway's morning briefs.
//!
//! It talks to the app over its outside access, as `nexus sessions` does: same socket, same grant, nothing sent to
//! Gateway. `list`, `show` and `history` read; `run`, `pause`, `resume` and `delete` act.
//!
//! A pause works from anywhere, a Nexus session included: turning a schedule off is always safe. `resume` turns one on,
//! so only the person runs it, on a terminal, after reading what it will run. It refuses when stdin is not a terminal
//! and when it runs in a Nexus session (`NEXUS_SESSION_ID`), before it reaches the app; the app refuses a session's
//! process too. `run` and `delete` act as the person and refuse in a session the same way.

use chrono::Local;
use serde_json::{Map, Value, json};

use crate::Context;
use crate::args::Args;
use crate::error::{CliError, Error, Result, usage};
use crate::json::pretty;
use crate::safe_text::safe_text;
use crate::schedules_view::{
    at_text, next_if_on, next_text, row_json, run_json, trigger_text, when_of, when_text, zone_label,
};
use crate::sessions::{CLIENT, Desktop, in_session, project_of};
use crate::style::{Style, pad_end};

pub const SCHEDULES_COMMANDS: &[(&str, &str)] = &[
    (
        "list [--project P] [--json]",
        "Every project's scheduled sessions: id, on or off, title, when it runs and its next run, in this computer's time zone",
    ),
    (
        "show <id> [--json]",
        "A schedule's prompt, project, agent, mode, times, daily cap and last run",
    ),
    (
        "history <id> [--json]",
        "A schedule's recent runs, newest first: when, what started it, how it went and the session it started",
    ),
    (
        "run <id> [--json]",
        "Start a session from the schedule now, even while it is off. It counts against the daily cap",
    ),
    (
        "pause <id> [--json]",
        "Turn a schedule off. This always works, from any terminal",
    ),
    (
        "resume <id> [--json]",
        "Turn a schedule on. It shows what the schedule runs and asks you first, so it needs a terminal and refuses in a Nexus session",
    ),
    (
        "delete <id> [--yes] [--json]",
        "Delete a schedule and its run history; the sessions it started stay. It asks first; --yes skips the question",
    ),
];

const USAGE: &str = "nexus schedules [list|show|history|run|pause|resume|delete]";

/// What the words ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Help,
    List { project: Option<String> },
    Show(String),
    History(String),
    Run(String),
    Pause(String),
    Resume(String),
    Delete { id: String, yes: bool },
}

/// The action `rest` (the words after `schedules`) and `args` name.
pub fn parse(rest: &[String], args: &Args) -> Result<Action> {
    let verb = rest.first().map(String::as_str).unwrap_or("list");
    let id = |usage_line: &str| -> Result<String> {
        match rest.get(1).map(|id| id.trim()) {
            Some(id) if !id.is_empty() => Ok(id.to_string()),
            _ => usage(
                "Name the schedule by its id, from nexus schedules list.",
                Some(usage_line),
            ),
        }
    };
    if verb != "delete" && args.has("yes") {
        let why = if verb == "resume" {
            "resume always asks you first; --yes does not skip it."
        } else {
            "--yes is for delete."
        };
        return usage(why, Some(USAGE));
    }
    Ok(match verb {
        "help" => Action::Help,
        "list" => Action::List {
            project: args.flag_set("project").map(String::from),
        },
        "show" => Action::Show(id("nexus schedules show <id>")?),
        "history" => Action::History(id("nexus schedules history <id>")?),
        "run" => Action::Run(id("nexus schedules run <id>")?),
        "pause" => Action::Pause(id("nexus schedules pause <id>")?),
        "resume" => Action::Resume(id("nexus schedules resume <id>")?),
        "delete" => Action::Delete {
            id: id("nexus schedules delete <id> [--yes]")?,
            yes: args.has("yes"),
        },
        other => return usage(format!("Unknown schedules command: {other}."), Some(USAGE)),
    })
}

/// Refuses `resume` before the app is reached: in a Nexus session, an agent may run it; without a terminal, nobody
/// reads the question. Agents never turn schedules on.
pub fn refuse_resume(ctx: &Context) -> Result<()> {
    if in_session(ctx) {
        return Err(CliError::hint(
            "Nothing was turned on. This command runs in a Nexus session, and only you turn a schedule on.",
            "Run nexus schedules resume in your own terminal, outside Nexus, or turn it on in Settings.",
        )
        .into());
    }
    if !ctx.interactive {
        return Err(CliError::hint(
            "Nothing was turned on. nexus schedules resume asks you first, and stdin is not a terminal.",
            "Run it in a terminal, or turn the schedule on in Settings.",
        )
        .into());
    }
    Ok(())
}

/// Refuses `run` and `delete` in a Nexus session, before the app is reached: both act as the person.
fn person_only(ctx: &Context, verb: &str) -> Result<()> {
    if !in_session(ctx) {
        return Ok(());
    }
    Err(CliError::hint(
        format!("Nothing was done. This command runs in a Nexus session, and `nexus schedules {verb}` acts as you."),
        "Run it in your own terminal, outside Nexus. A session may pause a schedule: nexus schedules pause <id>.",
    )
    .into())
}

pub fn schedules_help(style: &Style) -> Vec<String> {
    let mut lines = vec![format!("{}  {USAGE}", style.bold("Usage")), String::new()];
    let width = SCHEDULES_COMMANDS
        .iter()
        .map(|(usage, _)| usage.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    for (usage, text) in SCHEDULES_COMMANDS {
        lines.push(format!("  {}{text}", style.cyan(&pad_end(usage, width))));
    }
    lines.push(String::new());
    lines.push(
        style.dim("Scheduled sessions of Nexus for desktop. Gateway's routines (morning briefs) are nexus routines."),
    );
    lines.push(style.dim("Turn on Outside access in Nexus for desktop first: Settings, MCP servers."));
    lines
}

/// The app's list: the time zone it named, and its schedules.
struct Listed {
    zone: Option<String>,
    schedules: Vec<Value>,
}

fn listed(desktop: &Desktop, project: Option<&str>) -> Result<Listed> {
    let mut arguments = Map::new();
    if let Some(project) = project {
        arguments.insert("project".into(), json!(project));
    }
    let answer = desktop.call("list_schedules", Value::Object(arguments))?;
    Ok(Listed {
        zone: answer["timeZone"].as_str().map(String::from),
        schedules: answer["schedules"].as_array().cloned().unwrap_or_default(),
    })
}

/// The schedule `word` names among `schedules`: its id, else the one id that starts with it.
pub fn find<'a>(schedules: &'a [Value], word: &str) -> Result<&'a Value> {
    if let Some(exact) = schedules.iter().find(|schedule| schedule["id"] == word) {
        return Ok(exact);
    }
    let starting: Vec<&Value> = schedules
        .iter()
        .filter(|schedule| schedule["id"].as_str().is_some_and(|id| id.starts_with(word)))
        .collect();
    match starting.as_slice() {
        [one] => Ok(one),
        [] => Err(CliError::hint(format!("No schedule {word}."), "List them with nexus schedules list.").into()),
        many => {
            let ids: Vec<&str> = many.iter().filter_map(|schedule| schedule["id"].as_str()).collect();
            Err(CliError::new(format!(
                "{word} names {} schedules: {}. Give more of its id.",
                ids.len(),
                ids.join(", ")
            ))
            .into())
        }
    }
}

/// A text field, safe to print: an agent may have written it, so a control character shows as `[U+XXXX]` and cannot
/// redraw the question `resume` asks.
fn text(value: &Value, key: &str) -> String {
    safe_text(value[key].as_str().unwrap_or_default())
}

/// A schedule's id as the app knows it, for a call.
fn id_of(schedule: &Value) -> String {
    schedule["id"].as_str().unwrap_or_default().to_string()
}

/// A run's session, or why it started none.
fn outcome(run: &Value) -> String {
    safe_text(run["threadId"].as_str().or(run["note"].as_str()).unwrap_or_default())
}

fn project_name(schedule: &Value) -> String {
    match schedule["project"]["name"].as_str() {
        Some(name) => safe_text(name),
        None => format!("{} (no longer open)", text(schedule, "projectId")),
    }
}

fn agent_text(schedule: &Value) -> String {
    match schedule["model"].as_str() {
        Some(model) => format!("{}, model {}", text(schedule, "agent"), safe_text(model)),
        None => text(schedule, "agent"),
    }
}

/// The lines `show` and `resume` print about a schedule. `next` is its next run in words.
fn facts(schedule: &Value, zone: &str, next: &str) -> Vec<(&'static str, String)> {
    let mut facts = vec![
        ("Project", project_name(schedule)),
        ("Agent", agent_text(schedule)),
        ("Mode", text(schedule, "permissionMode")),
        (
            "When",
            when_of(schedule).map_or_else(String::new, |when| when_text(&when, zone)),
        ),
        ("Next run", next.to_string()),
        (
            "Daily cap",
            format!("{} runs", schedule["maxRunsPerDay"].as_u64().unwrap_or_default()),
        ),
    ];
    if let Some(by) = schedule["createdBy"].as_str() {
        facts.push(("Added by", format!("the agent of session {by}")));
    }
    facts
}

fn print_facts(say: &dyn Fn(&str), style: &Style, facts: &[(&str, String)]) {
    for (name, value) in facts {
        say(&format!("  {}{value}", style.dim(&pad_end(name, 11))));
    }
}

fn print_prompt(say: &dyn Fn(&str), style: &Style, schedule: &Value) {
    say(&format!("  {}", style.dim("Prompt")));
    for line in text(schedule, "prompt").lines() {
        say(&format!("    {line}"));
    }
}

/// Asks `question` on the terminal: true for y or yes. With `--json` the question goes to stderr, so stdout keeps
/// only the answer.
fn ask(ctx: &Context, question: &str, json: bool) -> bool {
    if json || !ctx.io.write(question) {
        ctx.io.err(question);
    }
    let answer = ctx.io.read_line().unwrap_or_default().trim().to_ascii_lowercase();
    answer == "y" || answer == "yes"
}

pub fn schedules_command(rest: &[String], ctx: &Context, args: &Args, json: bool, style: &Style) -> Result<i32> {
    let out = |line: &str| ctx.io.out(line);
    let print = |value: &Value| {
        ctx.io.out(&pretty(value));
        Ok(0)
    };
    let action = parse(rest, args)?;
    // Checked before the app is reached, so no access prompt opens for a command that will not run.
    match &action {
        Action::Resume(_) => refuse_resume(ctx)?,
        Action::Run(_) => person_only(ctx, "run")?,
        Action::Delete { yes, .. } => {
            person_only(ctx, "delete")?;
            if !yes && !ctx.interactive {
                return usage(
                    "delete asks you first, and stdin is not a terminal. Add --yes to delete without the question.",
                    Some("nexus schedules delete <id> --yes"),
                );
            }
        }
        _ => {}
    }
    if action == Action::Help {
        if json {
            return print(&json!({
                "usage": USAGE,
                "commands": ["list", "show", "history", "run", "pause", "resume", "delete"],
            }));
        }
        for line in schedules_help(style) {
            out(&line);
        }
        return Ok(0);
    }
    let desktop = Desktop::new(ctx, CLIENT)?;
    let project = match &action {
        Action::List { project: Some(project) } => Some(project_of(ctx, project)),
        _ => None,
    };
    let list = listed(&desktop, project.as_deref())?;
    let zone = list.zone.as_deref();
    let label = zone_label(zone, &Local);
    match action {
        Action::Help => Ok(0),
        Action::List { .. } => {
            if json {
                let rows: Vec<Value> = list.schedules.iter().map(|s| row_json(s, &Local, zone)).collect();
                return print(&json!({"timeZone": zone, "schedules": rows}));
            }
            if list.schedules.is_empty() {
                out("No scheduled sessions in Nexus for desktop.");
                return Ok(0);
            }
            for schedule in &list.schedules {
                let state = if schedule["enabled"] == true { "on" } else { "off" };
                let when = when_of(schedule).map_or_else(String::new, |when| when_text(&when, &label));
                out(&format!(
                    "{}  {}{}{}",
                    style.cyan(&text(schedule, "id")),
                    pad_end(state, 5),
                    text(schedule, "title"),
                    style.dim(&format!(
                        "  {when} · next {} · {}",
                        next_text(schedule, &Local, zone),
                        project_name(schedule)
                    ))
                ));
            }
            Ok(0)
        }
        Action::Show(word) => {
            let schedule = find(&list.schedules, &word)?;
            if json {
                return print(&json!({"timeZone": zone, "schedule": schedule}));
            }
            out(&style.bold(&text(schedule, "title")));
            let state = if schedule["enabled"] == true { "on" } else { "off" };
            out(&style.dim(&format!("{} · {state}", text(schedule, "id"))));
            print_prompt(&out, style, schedule);
            print_facts(
                &out,
                style,
                &facts(schedule, &label, &next_text(schedule, &Local, zone)),
            );
            match schedule["runs"].get(0) {
                Some(run) => out(&format!(
                    "  {}{} · {} · {}",
                    style.dim(&pad_end("Last run", 11)),
                    at_text(run["at"].as_i64().unwrap_or_default(), &Local, zone),
                    text(run, "status"),
                    outcome(run)
                )),
                None => out(&format!("  {}never", style.dim(&pad_end("Last run", 11)))),
            }
            Ok(0)
        }
        Action::History(word) => {
            let schedule = find(&list.schedules, &word)?;
            let runs = schedule["runs"].as_array().cloned().unwrap_or_default();
            if json {
                let runs: Vec<Value> = runs.iter().map(|run| run_json(run, &Local, zone)).collect();
                return print(&json!({"scheduleId": schedule["id"], "timeZone": zone, "runs": runs}));
            }
            if runs.is_empty() {
                out(&format!("{} has not run yet.", text(schedule, "id")));
                return Ok(0);
            }
            for run in &runs {
                out(&format!(
                    "{}  {}{}{}",
                    at_text(run["at"].as_i64().unwrap_or_default(), &Local, zone),
                    pad_end(trigger_text(&run["trigger"]), 9),
                    pad_end(&text(run, "status"), 9),
                    outcome(run)
                ));
            }
            Ok(0)
        }
        Action::Run(word) => {
            let id = id_of(find(&list.schedules, &word)?);
            let started = desktop.call("run_schedule", json!({"schedule_id": id}))?;
            if json {
                return print(&started);
            }
            let session = text(&started["session"], "id");
            out(&format!("Started {session}: {}", text(&started["session"], "title")));
            out(&style.dim(&format!("nexus sessions show {session}")));
            Ok(0)
        }
        Action::Pause(word) => {
            let id = id_of(find(&list.schedules, &word)?);
            // The app refuses a save whose project is gone; a delete still works then.
            let paused = desktop
                .call("pause_schedule", json!({"schedule_id": id}))
                .map_err(|error| match error {
                    Error::Cli(cause) if cause.hint.is_none() => CliError::hint(
                        cause.message,
                        format!("A delete always works: nexus schedules delete {id}"),
                    )
                    .into(),
                    other => other,
                })?;
            if json {
                return print(&paused);
            }
            if paused["changed"] == true {
                out(&format!("{id} is off. It runs no more until you turn it on."));
            } else {
                out(&format!("{id} was already off."));
            }
            Ok(0)
        }
        Action::Resume(word) => {
            let schedule = find(&list.schedules, &word)?;
            let id = id_of(schedule);
            if schedule["enabled"] == true {
                if json {
                    return print(&json!({"schedule": schedule, "changed": false}));
                }
                out(&format!("{id} is already on."));
                return Ok(0);
            }
            let now = Local::now().timestamp_millis();
            let next = next_if_on(schedule, now, &Local)
                .map_or_else(|| "only when started".into(), |at| at_text(at, &Local, zone));
            // With --json, stdout keeps only the answer: the summary and the question go to stderr.
            let say = |line: &str| if json { ctx.io.err(line) } else { ctx.io.out(line) };
            say(&format!("Turn on “{}” ({id})?", text(schedule, "title")));
            print_prompt(&say, style, schedule);
            print_facts(&say, style, &facts(schedule, &label, &next));
            if !ask(ctx, "Turn it on? [y/N] ", json) {
                return Err(CliError::new("Nothing was turned on.").into());
            }
            let resumed = desktop.call("resume_schedule", json!({"schedule_id": id}))?;
            if json {
                return print(&resumed);
            }
            out(&format!(
                "{id} is on. Next run: {}.",
                next_text(&resumed["schedule"], &Local, zone)
            ));
            Ok(0)
        }
        Action::Delete { id: word, yes } => {
            let schedule = find(&list.schedules, &word)?;
            let id = id_of(schedule);
            if !yes {
                let question = format!(
                    "Delete “{}” ({id}) and its run history? The sessions it started stay. [y/N] ",
                    text(schedule, "title")
                );
                if !ask(ctx, &question, json) {
                    return Err(CliError::new("Nothing was deleted.").into());
                }
            }
            let deleted = desktop.call("delete_schedule", json!({"schedule_id": id}))?;
            if json {
                return print(&deleted);
            }
            out(&format!("Deleted {id}."));
            Ok(0)
        }
    }
}

#[cfg(test)]
#[path = "schedules_tests.rs"]
mod tests;
