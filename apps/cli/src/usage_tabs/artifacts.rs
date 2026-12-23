//! `nexus analytics artifacts`: the Artifacts tab of Usage in Nexus UI (`artifacts-tab.tsx`, `artifacts.ts`). Owners and
//! admins.
//!
//! One read, `GET /v1/analytics/artifacts` with the span and `top=10`: what the organization shared (pages, chats and
//! coding sessions with a share), the shares per day and by audience, the top authors, and the shares outside the
//! organization.
//! The tab asks for at most 366 days. This verb sends the span as asked, and Gateway answers a longer one with its own
//! 400.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{Read, count, head, read_first, span_path, table, tiles};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n, s, s_nonempty};
use crate::style::{Style, col, list, right, rows_of};

const ROUTE: &str = "/v1/analytics/artifacts";
pub(super) const EXPORT: &str = "/v1/analytics/artifacts/authors/export";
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
    let mut lines = vec![head(style, "Artifacts", artifacts.value(), cmd), String::new()];
    let Some(body) = artifacts.value() else {
        lines.extend(artifacts.missing_text(style, ROUTE));
        return lines;
    };
    let published = body.get("published").cloned().unwrap_or(Value::Null);
    let external = body.get("external").cloned().unwrap_or(Value::Null);
    // Opens and reports are counted since each share was made, not over the span: the tiles say so.
    let noted = |figure: Option<String>, note: &str| {
        figure.map(|figure| format!("{figure} {} {}", style.bullet, style.dim(note)))
    };
    let opens = noted(count(&external, "opens"), "all time");
    let reports = noted(
        count(&external, "reports"),
        "of public links, since each share was made",
    );
    lines.extend(tiles(
        style,
        vec![
            ("Pages published", count(&published, "pages")),
            ("Chats shared", count(&published, "chats")),
            ("Sessions shared", count(&published, "sessions")),
            ("Opens outside", opens),
        ],
    ));
    let outside = tiles(
        style,
        vec![
            ("Readers outside", count(&external, "readers")),
            ("Access requests", count(&external, "requests")),
            ("Reports", reports),
        ],
    );
    let mut sections = vec![days(style, body), audiences(style, body), top_authors(style, body)];
    if !outside.is_empty() {
        let mut section = vec![style.bold("Outside the organization")];
        section.extend(outside);
        sections.push(section);
    }
    for section in sections.into_iter().filter(|section| !section.is_empty()) {
        lines.push(String::new());
        lines.extend(section);
    }
    lines
}

/// The shares per day, newest first. A day the answer leaves out has no row, and a day with no count has none either:
/// the web fills both with 0, and this does not. A real 0 prints as 0. The first entry of a day counts, as the web's.
fn days(style: &Style, body: &Value) -> Vec<String> {
    let mut by_day: BTreeMap<&str, Option<String>> = BTreeMap::new();
    for entry in a(body, "series") {
        if let Some(day) = s_nonempty(entry, "day") {
            by_day.entry(day).or_insert_with(|| count(entry, "published"));
        }
    }
    let rows = by_day
        .into_iter()
        .rev()
        .map(|(day, shares)| (day.to_string(), vec![shares]))
        .collect();
    let shown = table(style, &[col("Day"), right("Shares")], rows);
    if shown.is_empty() {
        return shown;
    }
    let mut lines = vec![style.bold("Shares per day")];
    lines.extend(shown);
    lines
}

/// The audiences in the route's order. One the answer leaves out has no row, never a 0.
fn audiences(style: &Style, body: &Value) -> Vec<String> {
    let entries = a(body, "byAudience");
    let rows = AUDIENCES
        .iter()
        .map(|(id, label)| {
            let shares = entries
                .iter()
                .find(|entry| s(entry, "audience") == Some(*id))
                .and_then(|entry| count(entry, "count"));
            (label.to_string(), vec![shares])
        })
        .collect();
    let shown = table(style, &[col("Audience"), right("Shares")], rows);
    if shown.is_empty() {
        return shown;
    }
    let mut lines = vec![style.bold("By audience")];
    lines.extend(shown);
    lines
}

/// The top authors as ranks, not counts: the person's id, most shares first.
fn top_authors(style: &Style, body: &Value) -> Vec<String> {
    let mut lines = vec![style.bold("Top authors")];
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
    fn days_come_newest_first_with_a_real_zero_and_no_row_for_a_gap() {
        let style = Style::new(false);
        let body = json!({ "series": [
            { "day": "2026-10-01", "published": 2 },
            { "day": "2026-10-02", "published": 0 },
            { "day": "2026-10-03", "published": null },
            { "day": "2026-10-04", "published": 5 },
            { "day": "2026-10-04", "published": 9 },
            { "published": 4 },
        ] });
        let shown = days(&style, &body).join("\n");
        let at = |day: &str| shown.find(day).unwrap_or_else(|| panic!("no {day}:\n{shown}"));
        assert!(
            at("2026-10-04") < at("2026-10-02") && at("2026-10-02") < at("2026-10-01"),
            "{shown}"
        );
        assert!(!shown.contains("2026-10-03") && !shown.contains('9'), "{shown}");
        assert!(days(&style, &json!({ "series": [] })).is_empty());
    }

    #[test]
    fn no_authors_is_an_empty_list() {
        assert!(ranks(&json!({})).is_empty());
    }
}
