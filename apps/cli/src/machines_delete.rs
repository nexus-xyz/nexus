//! `nexus machines delete`: delete cloud machines (`DELETE /v1/cloud/machines/{id}`), by id or picked in bulk.
//!
//! By id, it deletes at once; a machine Gateway no longer has (404 or 410) counts as deleted. In bulk, `--archived`
//! picks the machines of archived sessions, `--orphans` those whose session is deleted or gone (`sessionState`
//! `deleted` or `none`) and `--sleeping` the sleeping ones; together they pick any of them. `--older-than 7d` keeps those
//! asleep (else made) that long ago. A bot's machine (`managedBy`) is never picked. A bulk delete only lists what it
//! would delete, as `--dry-run` does, until `--confirm DELETE`, as `nexus auth delete-account` takes it. A Gateway that
//! does not say `sessionState` cannot serve `--archived` or `--orphans`: they refuse rather than guess.
//!
//! `--json` prints `{ "dryRun", "selected", "deleted", "failed": [{ "id", "error" }] }`. Any failed delete exits 1.

use serde_json::{Value, json};

use crate::cli::Cmd;
use crate::client::enc;
use crate::error::{CliError, Error, Result, to_cli_error, usage};
use crate::json::{a, js_string, s, t};
use crate::machines::{session, session_state};
use crate::style::{Row, ago, col, flex, list, now_ms, parse_ms};

/// What `--confirm` takes, in capitals.
const CONFIRMATION: &str = "DELETE";

const USAGE: &str = "Usage: nexus machines delete <id>... | nexus machines delete --archived|--orphans|--sleeping [--older-than <age>] [--dry-run] [--confirm DELETE]";
const LIST_HINT: &str = "`nexus machines` lists your machines and their ids.";

/// Which machines a bulk delete or a filtered list picks: any machine that one of them picks.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pick {
    pub archived: bool,
    pub orphans: bool,
    pub sleeping: bool,
}

impl Pick {
    pub fn any(self) -> bool {
        self.archived || self.orphans || self.sleeping
    }

    fn picks(self, machine: &Value) -> bool {
        let session = s(machine, "sessionState");
        (self.archived && session == Some("archived"))
            || (self.orphans && matches!(session, Some("deleted" | "none")))
            || (self.sleeping && s(machine, "state") == Some("sleeping"))
    }
}

/// The machines `by` picks, never a bot's. Refused when it picks by session state and Gateway does not say one.
pub fn pick(machines: &[Value], by: Pick) -> Result<Vec<&Value>> {
    let ours: Vec<&Value> = machines.iter().filter(|machine| !t(machine, "managedBy")).collect();
    let unsaid = ours.iter().any(|machine| s(machine, "sessionState").is_none());
    if (by.archived || by.orphans) && unsaid {
        return Err(CliError::hint(
            "This Gateway does not say what became of each machine's session, so --archived and --orphans cannot pick machines. Nothing was deleted.",
            "Delete machines by id with `nexus machines delete <id>`, or pick sleeping ones with --sleeping.",
        )
        .with_code("machines_session_state_unavailable")
        .into());
    }
    Ok(ours.into_iter().filter(|machine| by.picks(machine)).collect())
}

/// `7d` or `12h` in milliseconds; `None` for anything else.
fn age_ms(text: &str) -> Option<f64> {
    let (number, unit) = match (text.strip_suffix('d'), text.strip_suffix('h')) {
        (Some(number), _) => (number, 86_400_000.0),
        (_, Some(number)) => (number, 3_600_000.0),
        _ => return None,
    };
    Some(number)
        .filter(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|number| number.parse::<u32>().ok())
        .filter(|number| *number > 0)
        .map(|number| f64::from(number) * unit)
}

/// Since when the machine sleeps, else when it was made; `None` when Gateway says neither.
fn since(machine: &Value) -> Option<f64> {
    s(machine, "sleepingSince")
        .and_then(parse_ms)
        .or_else(|| s(machine, "createdAt").and_then(parse_ms))
}

enum Outcome {
    Deleted,
    AlreadyGone,
    Failed(String),
}

fn delete_one(id: &str, cmd: &Cmd) -> Outcome {
    match cmd.core.delete(&format!("/v1/cloud/machines/{}", enc(id))) {
        Ok(_) => Outcome::Deleted,
        Err(Error::Core(error)) if matches!(error.status, 404 | 410) => Outcome::AlreadyGone,
        Err(error) => Outcome::Failed(to_cli_error(&error, &cmd.config.url).message),
    }
}

/// Delete each of `ids`, one after the other, and say how each went. Exit 1 when any failed.
fn delete_all(ids: &[String], cmd: &Cmd) -> i32 {
    let outcomes: Vec<(&String, Outcome)> = ids.iter().map(|id| (id, delete_one(id, cmd))).collect();
    let failed: Vec<Value> = outcomes
        .iter()
        .filter_map(|(id, outcome)| match outcome {
            Outcome::Failed(error) => Some(json!({ "id": id, "error": error })),
            _ => None,
        })
        .collect();
    let code = i32::from(!failed.is_empty());
    if cmd.json {
        let deleted: Vec<&String> = outcomes
            .iter()
            .filter(|(_, outcome)| !matches!(outcome, Outcome::Failed(_)))
            .map(|(id, _)| *id)
            .collect();
        cmd.print(&json!({ "dryRun": false, "selected": ids, "deleted": deleted, "failed": failed }));
        return code;
    }
    let style = cmd.style;
    for (id, outcome) in &outcomes {
        cmd.out(match outcome {
            Outcome::Deleted => format!("{} Deleted {id}.", style.ok),
            Outcome::AlreadyGone => format!("{} {id} was already deleted.", style.ok),
            Outcome::Failed(error) => format!("{} {id} was not deleted: {error}", style.fail),
        });
    }
    code
}

/// What a dry run would delete. `machines` has what Gateway said of them, when it was read.
fn would_delete(ids: &[String], machines: &[&Value], cmd: &Cmd) -> i32 {
    if cmd.json {
        return cmd.print(&json!({ "dryRun": true, "selected": ids, "deleted": [], "failed": [] }));
    }
    let style = cmd.style;
    if ids.is_empty() {
        cmd.out("No cloud machines match. Nothing was deleted.");
        return 0;
    }
    let count = ids.len();
    cmd.out(format!(
        "{} Would delete {count} machine{}, and their disks:",
        style.warn,
        if count == 1 { "" } else { "s" }
    ));
    if machines.is_empty() {
        cmd.lines(ids.iter().map(|id| format!("  {id}")));
    } else {
        let rows: Vec<Row> = machines
            .iter()
            .map(|machine| Row {
                cells: vec![
                    js_string(machine.get("id")),
                    js_string(machine.get("state")),
                    session_state(machine).unwrap_or("–").to_string(),
                    s(machine, "sleepingSince")
                        .or(s(machine, "createdAt"))
                        .map_or_else(|| "–".into(), ago),
                    session(machine),
                ],
                ..Row::default()
            })
            .collect();
        let columns = [
            col("Id"),
            col("State"),
            col("Session state"),
            col("Since"),
            flex("Session"),
        ];
        cmd.lines(list(style, &columns, rows, None));
    }
    cmd.out(style.dim("Nothing was deleted. Add --confirm DELETE to delete them."));
    0
}

pub fn delete_command(ids: &[String], cmd: &Cmd) -> Result<i32> {
    let by = Pick {
        archived: cmd.has("archived"),
        orphans: cmd.has("orphans"),
        sleeping: cmd.has("sleeping"),
    };
    let confirm = cmd.flag("confirm");
    if cmd.has("confirm") || confirm.is_some_and(|typed| typed != CONFIRMATION) {
        return usage(
            format!("--confirm takes {CONFIRMATION}, in capitals. Nothing was deleted."),
            Some("Run it without --confirm first to see what it would delete."),
        );
    }
    let older = cmd.flag("older-than");
    if by.any() && !ids.is_empty() {
        return usage(
            "Name machines by id, or pick them with --archived, --orphans or --sleeping, not both.",
            Some(USAGE),
        );
    }
    if !by.any() {
        if older.is_some() || cmd.has("older-than") {
            return usage("--older-than narrows --archived, --orphans or --sleeping.", Some(USAGE));
        }
        if ids.is_empty() {
            return usage(USAGE, Some(LIST_HINT));
        }
        if cmd.has("dry-run") {
            return Ok(would_delete(ids, &[], cmd));
        }
        return Ok(delete_all(ids, cmd));
    }
    let age = match older {
        None if !cmd.has("older-than") => None,
        given => match given.and_then(age_ms) {
            Some(age) => Some(age),
            None => return usage("--older-than takes an age such as 7d or 12h.", Some(USAGE)),
        },
    };
    let answer = cmd.core.get("/v1/cloud/machines")?;
    let now = now_ms();
    let picked: Vec<&Value> = pick(a(&answer, "machines"), by)?
        .into_iter()
        .filter(|machine| age.is_none_or(|age| since(machine).is_some_and(|at| now - at >= age)))
        .collect();
    let picked_ids: Vec<String> = picked.iter().map(|machine| js_string(machine.get("id"))).collect();
    if cmd.has("dry-run") || confirm.is_none() {
        return Ok(would_delete(&picked_ids, &picked, cmd));
    }
    Ok(delete_all(&picked_ids, cmd))
}

#[cfg(test)]
mod tests {
    use super::age_ms;

    #[test]
    fn reads_an_age_in_days_or_hours() {
        assert_eq!(age_ms("7d"), Some(7.0 * 86_400_000.0));
        assert_eq!(age_ms("12h"), Some(12.0 * 3_600_000.0));
        for wrong in ["7", "0d", "d", "-1d", "1.5d", "7w"] {
            assert_eq!(age_ms(wrong), None, "{wrong}");
        }
    }
}
