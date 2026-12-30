//! `nexus analytics coding-agents|cloud|artifacts|adoption`: the Usage tabs of Nexus UI that the CLI did not read.
//! Each verb reads the routes its tab reads, over the same span, and prints them the same way:
//!
//! - A head line: the tab's name, then the span Gateway answered for.
//! - Tiles as `kv` pairs, then one table per breakdown.
//! - A figure Gateway sends as `null` stays out: no tile, no column when no row has it, no row when it
//!   has no figure. A single gap in a column that has figures prints a dash. A section with no figure at all stays
//!   out, title included.
//! - A route this Gateway does not serve (404, or 405 `method_not_allowed`) says so: an older Gateway lacks the
//!   read. It is not called unmeasured.
//! - A read that failed prints "Did not load" with Gateway's message. The verb's first read failing fails the verb,
//!   except Cloud, which keeps its machine figures when spend fails and fails on a 403, as its tab does.
//! - `--json` prints one object: each read's body as Gateway sent it (its `null` figures kept), `null` for an
//!   unserved route, and `{"error": {"status", "code", "message"}}` for a read that failed.

pub mod adoption;
pub mod artifacts;
pub mod cloud;
pub mod coding_agents;

use serde_json::{Value, json};

use crate::cli::Cmd;
use crate::client::search;
use crate::error::{Error, Result, usage};
use crate::exports;
use crate::json::{js_string, n_opt, s};
use crate::style::{Column, Style, kv, list, locale, pairs, rows_of};

/// The verbs, as `nexus analytics <verb>`, and the Usage tab each reads.
pub const TABS: &[(&str, &str)] = &[
    (
        "coding-agents",
        "Coding agents: sessions and outcomes, pull requests and own-plan usage",
    ),
    ("cloud", "Cloud: cloud spend, sessions started and machine hours"),
    (
        "artifacts",
        "Artifacts: pages, chats and sessions published, and their reach outside",
    ),
    ("adoption", "Adoption: active engineers per day, by product"),
];

pub const DID_NOT_LOAD: &str = "Did not load";

/// The usage report's filters. The tabs read the whole organization.
const REPORT_ONLY: &[&str] = &["by", "team", "depth", "under", "person", "model", "provider", "product"];
const FILE_ONLY: &[&str] = &["cursor", "out", "csv", "jsonl"];

/// `nexus analytics <tab>`, or `None` when `tab` names no tab.
pub fn tab_command(tab: &str, cmd: &Cmd) -> Option<Result<i32>> {
    let (command, export_base): (fn(&Cmd) -> Result<i32>, _) = match tab {
        "coding-agents" => (coding_agents::command, None),
        "cloud" => (cloud::command, Some(cloud::EXPORT)),
        "artifacts" => (artifacts::command, Some(artifacts::EXPORT)),
        "adoption" => (adoption::command, None),
        _ => return None,
    };
    if let Some(base) = export_base {
        match exports::format(cmd) {
            Ok(Some(format)) => return Some(export_tab(cmd, tab, base, format)),
            Ok(None) => {}
            Err(error) => return Some(Err(error)),
        }
    }
    if let Some(flag) = REPORT_ONLY
        .iter()
        .chain(FILE_ONLY)
        .find(|name| exports::given(cmd, name))
    {
        return Some(usage(
            format!("--{flag} does not apply to nexus analytics {tab}: it reads the whole organization."),
            Some("Give the span with --from, --to or --days."),
        ));
    }
    Some(command(cmd))
}

fn export_tab(cmd: &Cmd, tab: &str, base: &str, format: &str) -> Result<i32> {
    exports::check_out(cmd)?;
    if let Some(flag) = REPORT_ONLY.iter().find(|name| exports::given(cmd, name)) {
        return usage(format!("--{flag} does not apply to the {tab} file."), None);
    }
    let (from, to) = crate::teams::report_span(cmd)?;
    let query = exports::filters(cmd, &["from", "to", "cursor"], from, to);
    exports::write_file(cmd, base, format, &query)
}

/// What one read gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    Served(Value),
    /// This Gateway does not serve the route yet.
    Unserved,
    Failed(Box<Error>),
}

impl Read {
    pub fn value(&self) -> Option<&Value> {
        match self {
            Read::Served(value) => Some(value),
            _ => None,
        }
    }

    /// The read in `--json`: the body, `null` when unserved, an `error` object when it failed.
    pub fn json(&self) -> Value {
        match self {
            Read::Served(value) => value.clone(),
            Read::Unserved => Value::Null,
            Read::Failed(error) => match error.as_ref() {
                Error::Core(core) => json!({ "error": {
                    "status": core.status, "code": core.code, "message": core.message,
                } }),
                other => json!({ "error": { "message": error_text(other) } }),
            },
        }
    }

    /// Why a read has no body: the route this Gateway does not serve, or "Did not load: <message>". `None` when it
    /// was served. `route` is the path without its query, as `GET <route>` names it.
    pub fn missing_text(&self, style: &Style, route: &str) -> Option<String> {
        match self {
            Read::Served(_) => None,
            Read::Unserved => Some(style.dim(&unserved_text(route))),
            Read::Failed(error) => Some(style.yellow(&format!("{DID_NOT_LOAD}: {}", error_text(error)))),
        }
    }

    /// A figure from the body: `f`'s figure when served, "Did not load" when the read failed, and `None` (left out)
    /// when the route is not served, which a note under the tiles names.
    pub fn figure(&self, style: &Style, f: impl FnOnce(&Value) -> Option<String>) -> Option<String> {
        match self {
            Read::Served(body) => f(body),
            Read::Unserved => None,
            Read::Failed(_) => Some(style.yellow(DID_NOT_LOAD)),
        }
    }
}

/// What an older Gateway lacks: `This Gateway does not serve GET <route> yet.`
pub fn unserved_text(route: &str) -> String {
    format!("This Gateway does not serve GET {route} yet.")
}

fn error_text(error: &Error) -> String {
    match error {
        Error::Core(core) => core.message.clone(),
        Error::Cli(cli) => cli.message.clone(),
        Error::Transport(transport) => format!("{transport:?}"),
    }
}

/// A route this Gateway does not serve: 404, or 405 `method_not_allowed` (the web's `unlessUnserved`).
fn unserved(error: &Error) -> bool {
    matches!(error, Error::Core(core)
        if core.status == 404 || (core.status == 405 && core.code.as_deref() == Some("method_not_allowed")))
}

/// One read. Never an `Err`: the caller decides whether a failure fails the verb.
pub fn read(cmd: &Cmd, path: &str) -> Read {
    match cmd.core.get(path) {
        Ok(value) => Read::Served(value),
        Err(error) if unserved(&error) => Read::Unserved,
        Err(error) => Read::Failed(Box::new(error)),
    }
}

/// The verb's first read: its failure fails the verb, as the tab shows its error state.
pub fn read_first(cmd: &Cmd, path: &str) -> Result<Read> {
    match read(cmd, path) {
        Read::Failed(error) => Err(*error),
        other => Ok(other),
    }
}

/// `from` and `to` as `nexus analytics` takes them (`--from`, `--to`, `--days`), then `extra`: the route's path with
/// its query. No span sends the current UTC month to date, as the web's tab and `nexus analytics` do.
pub fn span_path(cmd: &Cmd, route: &str, extra: &[(&str, &str)]) -> Result<String> {
    let (from, to) = crate::teams::report_span(cmd)?;
    let mut query: Vec<(&str, Option<String>)> = vec![("from", from), ("to", to)];
    query.extend(extra.iter().map(|(key, value)| (*key, Some(value.to_string()))));
    Ok(format!("{route}{}", search(&query)))
}

/// `<Title> · <from> → <to>`, from the body Gateway answered with; the span as asked when it echoes none.
pub fn head(style: &Style, title: &str, body: Option<&Value>, cmd: &Cmd) -> String {
    let from = body
        .and_then(|body| s(body, "from"))
        .map(String::from)
        .or_else(|| cmd.flag("from").map(String::from));
    let to = body
        .and_then(|body| s(body, "to"))
        .map(String::from)
        .or_else(|| cmd.flag("to").map(String::from));
    match (from, to) {
        (Some(from), Some(to)) => format!("{} {} {from} → {to}", style.bold(title), style.bullet),
        _ => style.bold(title),
    }
}

/// A count; `None` when Gateway sent `null` or nothing.
pub fn count(value: &Value, key: &str) -> Option<String> {
    n_opt(value, key).map(locale)
}

/// A share from 0 to 1 as a percentage; `None` when Gateway sent `null` or nothing.
pub fn rate(value: &Value, key: &str) -> Option<String> {
    n_opt(value, key).map(|share| format!("{}%", crate::style::js_number((share * 1000.0).round() / 10.0)))
}

/// A duration in milliseconds as `~12 min`, `~40 s` or `~1.5 h`; `None` when Gateway sent `null` or nothing.
pub fn duration(value: &Value, key: &str) -> Option<String> {
    let seconds = n_opt(value, key)? / 1000.0;
    Some(if seconds < 60.0 {
        format!("~{} s", seconds.round())
    } else if seconds < 3600.0 {
        format!("~{} min", (seconds / 60.0).round())
    } else {
        format!("~{} h", crate::style::js_number((seconds / 360.0).round() / 10.0))
    })
}

/// The tiles that have a figure, as `kv` pairs; a tile with none stays out.
pub fn tiles(style: &Style, entries: Vec<(&str, Option<String>)>) -> Vec<String> {
    let shown: Vec<(String, String)> = entries
        .into_iter()
        .filter_map(|(label, figure)| figure.map(|figure| kv(label, figure)))
        .collect();
    pairs(style, &shown)
}

/// A table of rows, each a name and its figures. A column with no figure in any row stays out, and so does a row
/// with no figure in any kept column; a gap in a kept column prints a dash. No row left: no lines.
pub fn table(style: &Style, columns: &[Column], rows: Vec<(String, Vec<Option<String>>)>) -> Vec<String> {
    let kept: Vec<usize> = (0..columns.len().saturating_sub(1))
        .filter(|index| {
            rows.iter()
                .any(|(_, cells)| cells.get(*index).is_some_and(Option::is_some))
        })
        .collect();
    let mut heads = vec![columns[0]];
    heads.extend(kept.iter().map(|index| columns[index + 1]));
    let cells: Vec<Vec<String>> = rows
        .into_iter()
        .filter(|(_, cells)| kept.iter().any(|index| cells.get(*index).is_some_and(Option::is_some)))
        .map(|(name, cells)| {
            let mut row = vec![name];
            row.extend(
                kept.iter()
                    .map(|index| cells.get(*index).cloned().flatten().unwrap_or_else(|| style.dim("–"))),
            );
            row
        })
        .collect();
    if cells.is_empty() {
        return Vec::new();
    }
    list(style, &heads, rows_of(cells), None)
}

/// A key as Gateway sent it, for a row's first cell.
pub fn key_text(value: &Value, key: &str) -> String {
    js_string(value.get(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CoreError;

    fn core(status: u16, code: Option<&str>) -> Error {
        Error::Core(Box::new(CoreError {
            status,
            message: "nope".into(),
            code: code.map(String::from),
            interval: None,
            details: None,
        }))
    }

    #[test]
    fn an_unserved_route_is_not_a_failure() {
        assert!(unserved(&core(404, None)));
        assert!(unserved(&core(405, Some("method_not_allowed"))));
        assert!(!unserved(&core(405, None)));
        assert!(!unserved(&core(403, Some("role_required"))));
        assert!(!unserved(&core(500, None)));
    }

    #[test]
    fn a_missing_figure_is_left_out_never_zero() {
        let body = json!({ "a": null, "b": 0, "rate": 0.875, "ms": 720_000 });
        assert_eq!(count(&body, "a"), None);
        assert_eq!(count(&body, "missing"), None);
        assert_eq!(count(&body, "b").as_deref(), Some("0"));
        assert_eq!(rate(&body, "rate").as_deref(), Some("87.5%"));
        assert_eq!(rate(&body, "a"), None);
        assert_eq!(duration(&body, "ms").as_deref(), Some("~12 min"));
        assert_eq!(duration(&body, "a"), None);
    }

    #[test]
    fn a_tile_with_no_figure_stays_out() {
        let style = Style::new(false);
        let shown = tiles(&style, vec![("Sessions", Some("4".into())), ("Success rate", None)]).join("\n");
        assert!(shown.contains("Sessions") && !shown.contains("Success rate"), "{shown}");
    }

    #[test]
    fn a_table_drops_the_column_and_the_row_with_no_figure() {
        let style = Style::new(false);
        let columns = [
            crate::style::col("Agent"),
            crate::style::right("Sessions"),
            crate::style::right("Median"),
        ];
        let rows = vec![
            ("claude".to_string(), vec![Some("3".to_string()), None]),
            ("codex".to_string(), vec![None, None]),
            ("amp".to_string(), vec![None, None]),
        ];
        let shown = table(&style, &columns, rows).join("\n");
        assert!(shown.contains("claude") && shown.contains("Sessions"), "{shown}");
        assert!(!shown.contains("Median") && !shown.contains("codex"), "{shown}");
        let none = vec![("codex".to_string(), vec![None, None])];
        assert!(table(&style, &columns, none).is_empty());
    }

    #[test]
    fn an_unserved_route_says_the_gateway_lacks_it() {
        let style = Style::new(false);
        assert_eq!(
            Read::Unserved.missing_text(&style, "/v1/analytics/cloud").as_deref(),
            Some("This Gateway does not serve GET /v1/analytics/cloud yet.")
        );
        assert_eq!(Read::Served(json!({})).missing_text(&style, "/x"), None);
    }

    #[test]
    fn json_keeps_unserved_and_failed_reads_apart() {
        assert_eq!(Read::Unserved.json(), Value::Null);
        let failed = Read::Failed(Box::new(core(500, Some("boom")))).json();
        assert_eq!(failed["error"]["status"], 500);
        assert_eq!(failed["error"]["message"], "nope");
    }
}
