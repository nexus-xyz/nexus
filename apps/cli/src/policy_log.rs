//! `nexus policy log`: what agents did in the Code sessions on this computer, from the session log that the desktop app
//! and `nexus devices serve` keep here ([`nexus_workbench::action_log`]). It reads this computer alone and sends
//! nothing. `--json` prints one JSON object per line, for a log collector.

use std::collections::HashMap;
use std::path::PathBuf;

use nexus_workbench::action_log::{Action, What, actions};
use nexus_workbench::connection_view::mode_label;
use nexus_workbench::driver::label;
use nexus_workbench::event::Decision;
use nexus_workbench::store::Store;
use serde_json::{Value, json};

use crate::args::Args;
use crate::error::{Result, usage};
use crate::json::compact;
use crate::style::{Style, col, flex, iso, list, now_ms, parse_ms, rows_of};

/// How far back the log goes without `--since`, in days.
const DAYS: f64 = 7.0;

/// An action and the folder of its session's project.
type Line = (Action, Option<String>);

struct Read {
    lines: Vec<Line>,
    /// What is missing from `lines`, for the person to know that the log is not whole.
    missing: Vec<String>,
}

/// Prints the actions in `stores` through `out`. Returns the exit code: 1 when a part could not be read.
pub fn run(stores: &[PathBuf], args: &Args, json: bool, style: &Style, out: impl Fn(&str)) -> Result<i32> {
    let Some(since) = since(args.flag("since"), now_ms()) else {
        return usage("--since needs a duration or a day: 24h, 30d or 2026-12-01.", None);
    };
    let Read { lines, missing } = read(stores, since);
    let details = args.has("details");
    if json {
        lines.iter().for_each(|line| out(&compact(&object(line, details))));
    } else if lines.is_empty() {
        out("No agent actions in the Code sessions on this computer in that time.");
    } else {
        table(&lines, details, style).iter().for_each(|line| out(line));
    }
    for what in &missing {
        eprintln!("nexus: not in this log: {what}");
    }
    Ok(i32::from(!missing.is_empty()))
}

/// `24h`, `30d` or a day, as epoch ms; None when it is none of them.
fn since(value: Option<&str>, now: f64) -> Option<i64> {
    let Some(value) = value else {
        return Some((now - DAYS * 86_400_000.0) as i64);
    };
    let unit = match value.chars().last()? {
        'h' => 3_600_000.0,
        'd' => 86_400_000.0,
        _ => return parse_ms(value).map(|at| at as i64),
    };
    let count: u32 = value[..value.len() - 1].parse().ok()?;
    Some((now - f64::from(count) * unit) as i64)
}

fn read(stores: &[PathBuf], since: i64) -> Read {
    let mut read = Read {
        lines: Vec::new(),
        missing: Vec::new(),
    };
    for path in stores {
        if let Err(error) = read_store(path, since, &mut read) {
            read.missing.push(format!("{}: {error}", path.display()));
        }
    }
    read.lines.sort_by_key(|(action, _)| action.at);
    read
}

fn read_store(path: &std::path::Path, since: i64, read: &mut Read) -> nexus_workbench::store::Result<()> {
    let store = Store::open_reading(path)?.reader();
    let folders: HashMap<String, String> = store
        .projects()?
        .into_iter()
        .map(|project| (project.id, project.path))
        .collect();
    for logged in store.logged_threads()? {
        if !logged.known {
            let id = logged.id;
            read.missing
                .push(format!("session {id}, of an agent this version does not know"));
            continue;
        }
        let Some(record) = store.thread(&logged.id)? else {
            continue;
        };
        let events = store.events_after(&logged.id, 0)?;
        if events.last().is_none_or(|last| last.at < since) {
            continue;
        }
        let folder = folders.get(&record.summary.project_id);
        let recent = actions(&record.summary, &events, &store.terminal_commands(&logged.id)?)
            .into_iter()
            .filter(|action| action.at >= since);
        read.lines.extend(recent.map(|action| (action, folder.cloned())));
    }
    let custom = store.custom_sessions_since(since)?;
    if custom > 0 {
        let sessions = if custom == 1 { "session" } else { "sessions" };
        read.missing.push(format!(
            "{custom} custom ACP {sessions}, whose history Nexus keeps apart"
        ));
    }
    Ok(())
}

fn object((action, folder): &Line, details: bool) -> Value {
    let mut line = json!(action);
    line["at"] = json!(iso(action.at as f64));
    line["folder"] = json!(folder);
    if !details && let Some(line) = line.as_object_mut() {
        line.remove("target");
    }
    line
}

fn table(lines: &[Line], details: bool, style: &Style) -> Vec<String> {
    let row = |(action, _): &Line| {
        let (what, answer) = words(&action.what, details);
        vec![
            style.dim(&iso(action.at as f64)[..19].replacen('T', " ", 1)),
            label(action.agent).to_string(),
            action.mode.map_or("Unknown", mode_label).to_string(),
            what,
            answer.to_string(),
        ]
    };
    list(
        style,
        &[
            col("Time (UTC)"),
            col("Agent"),
            col("Mode"),
            flex("Action"),
            col("Approval"),
        ],
        rows_of(lines.iter().map(row).collect()),
        None,
    )
}

/// An action and who approved it, in words.
fn words(what: &What, details: bool) -> (String, &'static str) {
    match what {
        What::Tool {
            tool,
            asked,
            decision,
            decided_by,
            target,
            ..
        } => {
            use nexus_workbench::action_log::DecidedBy;
            let action = match target.as_ref().filter(|_| details) {
                // A command can carry any text, and a terminal runs the control characters it reads.
                Some(target) => crate::safe_text::safe_text(&format!("{tool}: {target}")),
                None => crate::safe_text::safe_text(tool),
            };
            let answer = match (asked, decision, decided_by) {
                (None, ..) => "Not recorded",
                (_, Some(Decision::Deny), Some(DecidedBy::Mode)) => "Refused by mode",
                (Some(false), ..) => "Not asked",
                (_, None, _) => "Waiting",
                (_, Some(Decision::Expired), _) => "No answer",
                (_, Some(Decision::Deny), _) => "Denied by person",
                (_, Some(_), Some(DecidedBy::Mode)) => "Allowed by mode",
                (_, Some(Decision::AllowSession), _) => "Allowed by person for the session",
                (_, Some(Decision::Allow), _) => "Allowed by person",
            };
            (action, answer)
        }
        What::ModeChanged => ("Mode changed".into(), ""),
        What::AgentChanged => ("Agent changed".into(), ""),
        What::LimitApplied { from } => (format!("Lowered from {}", mode_label(*from)), "Organization's limit"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_workbench::event::{PermissionMode, SessionAgent};

    const NOW: f64 = 1_800_000_000_000.0;

    fn line() -> Line {
        let what = What::Tool {
            tool: "Bash".into(),
            asked: Some(true),
            decision: Some(Decision::Allow),
            decided_by: Some(nexus_workbench::action_log::DecidedBy::Person),
            failed: Some(false),
            target: Some("git push".into()),
        };
        let action = Action {
            at: 1_800_000_000_000,
            session: "s1".into(),
            agent: SessionAgent::Claude,
            mode: Some(PermissionMode::Default),
            what,
        };
        (action, Some("/work/app".into()))
    }

    #[test]
    fn since_reads_hours_days_and_a_date() {
        assert_eq!(since(Some("24h"), NOW), Some(NOW as i64 - 86_400_000));
        assert_eq!(since(Some("2d"), NOW), Some(NOW as i64 - 2 * 86_400_000));
        assert_eq!(since(None, NOW), Some(NOW as i64 - 7 * 86_400_000));
        assert_eq!(
            since(Some("2026-12-01"), NOW),
            parse_ms("2026-12-01").map(|at| at as i64)
        );
        for wrong in ["", "soon", "h", "-1d", "é"] {
            assert_eq!(since(Some(wrong), NOW), None, "{wrong}");
        }
    }

    #[test]
    fn a_command_shows_only_with_details() {
        let plain = object(&line(), false);
        assert_eq!(plain["at"], iso(NOW));
        assert_eq!(
            (&plain["tool"], &plain["folder"]),
            (&json!("Bash"), &json!("/work/app"))
        );
        assert_eq!((&plain["asked"], &plain["decidedBy"]), (&json!(true), &json!("person")));
        assert!(plain.get("target").is_none());
        assert_eq!(object(&line(), true)["target"], "git push");
        let shown = |details| table(&[line()], details, &Style::new(false)).join("\n");
        assert!(shown(true).contains("Bash: git push") && shown(true).contains("Allowed by person"));
        assert!(!shown(false).contains("git push"));
    }

    #[test]
    fn an_answer_nobody_recorded_does_not_read_as_not_asked() {
        let (mut action, folder) = line();
        let What::Tool {
            asked,
            decision,
            decided_by,
            ..
        } = &mut action.what
        else {
            panic!("a tool call");
        };
        (*asked, *decision, *decided_by) = (None, None, None);
        assert_eq!(words(&action.what, false).1, "Not recorded");
        assert_eq!(object(&(action, folder), false)["asked"], Value::Null);
    }

    /// A log with a part missing must not pass for a whole one.
    #[test]
    fn a_store_that_does_not_open_is_said() {
        let read = read(&["/no/such/workbench.sqlite3".into()], 0);
        assert!(read.lines.is_empty());
        assert_eq!(read.missing.len(), 1);
    }
}
