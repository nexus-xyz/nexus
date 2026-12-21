//! `nexus analytics coding-agents|cloud|artifacts|adoption`: the Usage tabs of Nexus UI that the CLI did not read.
//! Each verb reads the routes its tab reads, over the same span, and prints them the same way:
//!
//! - A head line: the tab's name, then the span Gateway answered for.
//! - Tiles as `kv` pairs, then one table per breakdown.
//! - A figure Gateway sends as `null`, or a route this Gateway does not serve (404, or 405 `method_not_allowed`),
//!   prints "Not measured", never 0.
//! - A read that failed prints "Did not load" with Gateway's message. The verb's first read failing fails the verb.
//! - `--json` prints one object: each read's body as Gateway sent it, `null` for an unserved route, and
//!   `{"error": {"status", "code", "message"}}` for a read that failed.

pub mod adoption;
pub mod artifacts;
pub mod cloud;
pub mod coding_agents;

use serde_json::{Value, json};

use crate::cli::Cmd;
use crate::client::search;
use crate::error::{Error, Result};
use crate::json::{js_string, n_opt, s};
use crate::style::{Style, locale};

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

pub const NOT_MEASURED: &str = "Not measured";
pub const DID_NOT_LOAD: &str = "Did not load";

/// `nexus analytics <tab>`, or `None` when `tab` names no tab.
pub fn tab_command(tab: &str, cmd: &Cmd) -> Option<Result<i32>> {
    Some(match tab {
        "coding-agents" => coding_agents::command(cmd),
        "cloud" => cloud::command(cmd),
        "artifacts" => artifacts::command(cmd),
        "adoption" => adoption::command(cmd),
        _ => return None,
    })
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

    /// "Not measured" or "Did not load: <message>" for a read with no body; `None` when it was served.
    pub fn missing_text(&self, style: &Style) -> Option<String> {
        match self {
            Read::Served(_) => None,
            Read::Unserved => Some(style.dim(NOT_MEASURED)),
            Read::Failed(error) => Some(style.yellow(&format!("{DID_NOT_LOAD}: {}", error_text(error)))),
        }
    }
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
/// its query. No span sends none, and Gateway's default applies, as for `nexus analytics`.
pub fn span_path(cmd: &Cmd, route: &str, extra: &[(&str, &str)]) -> Result<String> {
    let mut query: Vec<(&str, Option<String>)> = vec![
        ("from", crate::teams::from_days(cmd, false)?),
        ("to", cmd.flag("to").map(String::from)),
    ];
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

/// A count, or "Not measured" when Gateway sent `null` or nothing.
pub fn count(style: &Style, value: &Value, key: &str) -> String {
    match n_opt(value, key) {
        Some(number) => locale(number),
        None => style.dim(NOT_MEASURED),
    }
}

/// A share from 0 to 1 as a percentage, or "Not measured".
pub fn rate(style: &Style, value: &Value, key: &str) -> String {
    match n_opt(value, key) {
        Some(share) => format!("{}%", crate::style::js_number((share * 1000.0).round() / 10.0)),
        None => style.dim(NOT_MEASURED),
    }
}

/// A duration in milliseconds as `~12 min`, `~40 s` or `~1.5 h`, or "Not measured".
pub fn duration(style: &Style, value: &Value, key: &str) -> String {
    let Some(ms) = n_opt(value, key) else {
        return style.dim(NOT_MEASURED);
    };
    let seconds = ms / 1000.0;
    if seconds < 60.0 {
        format!("~{} s", seconds.round())
    } else if seconds < 3600.0 {
        format!("~{} min", (seconds / 60.0).round())
    } else {
        format!("~{} h", crate::style::js_number((seconds / 360.0).round() / 10.0))
    }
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
    fn a_missing_figure_is_not_measured_never_zero() {
        let style = Style::new(false);
        let body = json!({ "a": null, "b": 0, "rate": 0.875, "ms": 720_000 });
        assert_eq!(count(&style, &body, "a"), NOT_MEASURED);
        assert_eq!(count(&style, &body, "missing"), NOT_MEASURED);
        assert_eq!(count(&style, &body, "b"), "0");
        assert_eq!(rate(&style, &body, "rate"), "87.5%");
        assert_eq!(rate(&style, &body, "a"), NOT_MEASURED);
        assert_eq!(duration(&style, &body, "ms"), "~12 min");
        assert_eq!(duration(&style, &body, "a"), NOT_MEASURED);
    }

    #[test]
    fn json_keeps_unserved_and_failed_reads_apart() {
        assert_eq!(Read::Unserved.json(), Value::Null);
        let failed = Read::Failed(Box::new(core(500, Some("boom")))).json();
        assert_eq!(failed["error"]["status"], 500);
        assert_eq!(failed["error"]["message"], "nope");
    }
}
