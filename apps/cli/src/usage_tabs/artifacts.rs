//! `nexus analytics artifacts`: the Artifacts tab of Usage in Nexus UI (`artifacts-tab.tsx`, `artifacts.ts`). Owners and
//! admins.
//!
//! One read, `GET /v1/analytics/artifacts` with the span and `top=10`: what the organization shared (pages, chats and
//! coding sessions with a share), the shares by audience, the top authors, and the shares outside the organization.
//! The tab asks for at most 366 days. This verb sends the span as asked, and Gateway answers a longer one with its own
//! 400.

use serde_json::{Value, json};

use super::{NOT_MEASURED, Read, count, head, read_first, span_path};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n, n_opt, s, s_nonempty};
use crate::style::{Style, col, kv, list, pairs, right, rows_of};

const ROUTE: &str = "/v1/analytics/artifacts";
/// How many authors the tab names (the route's own default).
const TOP_AUTHORS: usize = 10;

/// Every audience, in the route's order, with the tab's name for it.
const AUDIENCES: [(&str, &str); 5] = [
    ("org", "Organization"),
    ("teams", "Teams"),
    ("people", "People"),
    ("external", "People outside"),
    ("public", "Public link"),
];

pub fn command(cmd: &Cmd) -> Result<i32> {
    let top = TOP_AUTHORS.to_string();
    let artifacts = read_first(cmd, &span_path(cmd, ROUTE, &[("top", top.as_str())])?)?;
    if cmd.json {
        return Ok(cmd.print(&json!({ "artifacts": artifacts.json() })));
    }
    cmd.lines(lines(cmd, &artifacts));
    Ok(0)
}

fn lines(cmd: &Cmd, artifacts: &Read) -> Vec<String> {
    let style = cmd.style;
    let body = artifacts.value().cloned().unwrap_or(Value::Null);
    let published = body.get("published").cloned().unwrap_or(Value::Null);
    let external = body.get("external").cloned().unwrap_or(Value::Null);
    let opens = match n_opt(&external, "opens") {
        Some(_) => format!(
            "{} {} {}",
            count(style, &external, "opens"),
            style.bullet,
            style.dim("all time")
        ),
        None => count(style, &external, "opens"),
    };
    let mut lines = vec![head(style, "Artifacts", artifacts.value(), cmd), String::new()];
    lines.extend(pairs(
        style,
        &[
            kv("Pages published", count(style, &published, "pages")),
            kv("Chats shared", count(style, &published, "chats")),
            kv("Sessions shared", count(style, &published, "sessions")),
            kv("Opens outside", opens),
        ],
    ));
    match artifacts {
        Read::Served(_) => {}
        Read::Unserved => lines.push(style.dim(&format!(
            "  {NOT_MEASURED}: this Gateway does not serve GET {ROUTE} yet."
        ))),
        Read::Failed(_) => lines.extend(artifacts.missing_text(style).map(|text| format!("  {text}"))),
    }
    lines.push(String::new());
    lines.extend(audiences(style, artifacts, &body));
    lines.push(String::new());
    lines.extend(top_authors(style, artifacts, &body));
    lines.push(String::new());
    lines.push(style.bold("Outside the organization"));
    match artifacts.missing_text(style) {
        Some(text) => lines.push(format!("  {text}")),
        None => lines.extend(pairs(
            style,
            &[
                kv("Readers outside", count(style, &external, "readers")),
                kv("Access requests", count(style, &external, "requests")),
                kv("Reports", count(style, &external, "reports")),
            ],
        )),
    }
    lines
}

/// The five audiences in the route's order. One the answer leaves out is "Not measured", never 0.
fn audiences(style: &Style, artifacts: &Read, body: &Value) -> Vec<String> {
    let mut lines = vec![style.bold("By audience")];
    if let Some(text) = artifacts.missing_text(style) {
        lines.push(format!("  {text}"));
        return lines;
    }
    let entries = a(body, "byAudience");
    let rows = AUDIENCES
        .iter()
        .map(|(id, label)| {
            let shares = match entries.iter().find(|entry| s(entry, "audience") == Some(*id)) {
                Some(entry) => count(style, entry, "count"),
                None => style.dim(NOT_MEASURED),
            };
            vec![label.to_string(), shares]
        })
        .collect::<Vec<Vec<String>>>();
    lines.extend(list(style, &[col("Audience"), right("Shares")], rows_of(rows), None));
    lines
}

/// The top authors as ranks, not counts: the person's id, most shares first.
fn top_authors(style: &Style, artifacts: &Read, body: &Value) -> Vec<String> {
    let mut lines = vec![style.bold("Top authors")];
    if let Some(text) = artifacts.missing_text(style) {
        lines.push(format!("  {text}"));
        return lines;
    }
    let ranked = ranks(body);
    if ranked.is_empty() {
        lines.push(style.dim("  No one shared in this span."));
        return lines;
    }
    let rows = ranked
        .into_iter()
        .map(|(rank, user)| vec![rank.to_string(), user])
        .collect::<Vec<Vec<String>>>();
    lines.extend(list(style, &[right("Rank"), col("Person")], rows_of(rows), None));
    lines
}

/// `(rank, user id)`: one row per person, most shares first, at most `TOP_AUTHORS`. Authors with equal counts
/// share a rank (1, 2, 2, 4), as the web ranks them.
fn ranks(body: &Value) -> Vec<(usize, String)> {
    let mut counted: Vec<(String, u64)> = Vec::new();
    for author in a(body, "topAuthors") {
        let Some(user) = s_nonempty(author, "userId") else {
            continue;
        };
        if counted.iter().any(|(seen, _)| seen == user) {
            continue;
        }
        counted.push((user.to_string(), n(author, "count").max(0.0).round() as u64));
    }
    counted.sort_by_key(|(_, shares)| std::cmp::Reverse(*shares));
    counted.truncate(TOP_AUTHORS);
    counted
        .iter()
        .map(|(user, shares)| {
            let first = counted.iter().position(|(_, other)| other == shares).unwrap_or(0);
            (first + 1, user.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authors_with_equal_counts_share_a_rank() {
        let body = json!({ "topAuthors": [
            { "userId": "usr_c", "count": 2 },
            { "userId": "usr_a", "count": 5 },
            { "userId": "usr_b", "count": 2 },
            { "userId": "usr_a", "count": 9 },
            { "userId": "", "count": 7 },
            { "userId": "usr_d", "count": 1 },
        ] });
        assert_eq!(
            ranks(&body),
            vec![
                (1, "usr_a".to_string()),
                (2, "usr_c".to_string()),
                (2, "usr_b".to_string()),
                (4, "usr_d".to_string()),
            ]
        );
    }

    #[test]
    fn no_authors_is_an_empty_list() {
        assert!(ranks(&json!({})).is_empty());
    }
}
