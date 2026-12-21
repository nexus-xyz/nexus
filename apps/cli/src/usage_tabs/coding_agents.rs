//! `nexus analytics coding-agents`: Usage › Coding agents (`coding-agents-tab.tsx`). Sessions and their outcomes by agent
//! and by access route, pull requests and lines per agent, and own-plan usage, which is reported, not metered.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{NOT_MEASURED, Read, count, duration, head, key_text, rate, read, read_first, span_path};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n, n_opt, s, s_nonempty};
use crate::style::{Column, Style, col, kv, list, locale, pairs, right, rows_of, usd};

const SESSIONS: &str = "/v1/analytics/agents/sessions";
const PULL_REQUESTS: &str = "/v1/analytics/agents/pull-requests";
const OWN_PLAN: &str = "/v1/analytics/agents/subscription";
const ADOPTION: &str = "/v1/analytics/agents";

pub fn command(cmd: &Cmd) -> Result<i32> {
    let by_day = span_path(cmd, SESSIONS, &[("groupBy", "day")])?;
    let by_agent = span_path(cmd, SESSIONS, &[("groupBy", "agent")])?;
    let by_route = span_path(cmd, SESSIONS, &[("groupBy", "via")])?;
    let pull_requests = span_path(cmd, PULL_REQUESTS, &[("groupBy", "agent")])?;
    let own_plan = span_path(cmd, OWN_PLAN, &[("groupBy", "agent")])?;
    let adoption = span_path(cmd, ADOPTION, &[])?;

    let sessions = read_first(cmd, &by_day)?;
    let by_agent = read(cmd, &by_agent);
    let by_route = read(cmd, &by_route);
    let pull_requests = read(cmd, &pull_requests);
    let own_plan = read(cmd, &own_plan);
    let adoption = read(cmd, &adoption);

    if cmd.json {
        return Ok(cmd.print(&json!({
            "sessions": sessions.json(),
            "byAgent": by_agent.json(),
            "byRoute": by_route.json(),
            "pullRequests": pull_requests.json(),
            "ownPlan": own_plan.json(),
            "adoption": adoption.json(),
        })));
    }

    let style = cmd.style;
    let mut lines = vec![head(style, "Coding agents", sessions.value(), cmd), String::new()];
    let Some(totals) = sessions
        .value()
        .map(|body| body.get("totals").cloned().unwrap_or(Value::Null))
    else {
        lines.push(style.dim(&format!(
            "{NOT_MEASURED}: this Gateway does not count agent sessions yet."
        )));
        cmd.lines(lines);
        return Ok(0);
    };
    let engineers = active_engineers(&adoption).map_or_else(|| style.dim(NOT_MEASURED), |people| locale(people as f64));
    lines.extend(pairs(
        style,
        &[
            kv("Sessions", count(style, &totals, "started")),
            kv("Success rate", rate(style, &totals, "successRate")),
            kv("Median duration", duration(style, &totals, "medianDurationMs")),
            kv("Active engineers", engineers),
        ],
    ));
    let mut sections: Vec<Vec<String>> = Vec::new();
    if n_opt(&totals, "started") == Some(0.0) {
        sections.push(vec![style.dim("No agent sessions in this span.")]);
    } else {
        sections.push(outcomes(style, "By agent", "Agent", &by_agent));
        sections.push(outcomes(style, "By access route", "Access route", &by_route));
    }
    sections.push(pull_request_section(style, &pull_requests));
    sections.push(own_plan_section(style, &own_plan));
    for section in sections {
        lines.push(String::new());
        lines.extend(section);
    }
    cmd.lines(lines);
    Ok(0)
}

/// The distinct people with an agent session on any day, on either route; `None` when adoption was not read.
fn active_engineers(adoption: &Read) -> Option<usize> {
    let body = adoption.value()?;
    let mut people: HashSet<&str> = HashSet::new();
    for day in a(body, "days") {
        for route in ["people", "subscription"] {
            people.extend(a(day, route).iter().filter_map(|person| s(person, "userId")));
        }
    }
    Some(people.len())
}

/// A title, then its table, or why there is none.
fn section(style: &Style, title: &str, read: &Read, table: impl FnOnce(&Value) -> Vec<String>) -> Vec<String> {
    let mut lines = vec![style.bold(title)];
    match read.value() {
        Some(body) => lines.extend(table(body)),
        None => lines.extend(read.missing_text(style)),
    }
    lines
}

/// The body's groups as rows of a table, or a dim note when it has none.
fn groups_table(
    style: &Style,
    body: &Value,
    columns: &[Column],
    note: &str,
    row: impl Fn(&Value) -> Vec<String>,
) -> Vec<String> {
    let groups = a(body, "groups");
    if groups.is_empty() {
        return vec![style.dim(note)];
    }
    list(style, columns, rows_of(groups.iter().map(row).collect()), None)
}

/// Sessions by one key and their outcomes. Running: started, with no outcome yet.
fn outcomes(style: &Style, title: &str, key: &str, read: &Read) -> Vec<String> {
    section(style, title, read, |body| {
        let columns = [
            col(key),
            right("Sessions"),
            right("Succeeded"),
            right("Failed"),
            right("Interrupted"),
            right("Lost"),
            right("Running"),
            right("Success rate"),
            right("Median"),
        ];
        let note = "No sessions in this breakdown.";
        groups_table(style, body, &columns, &note, |group| {
            let running = match n_opt(group, "started") {
                Some(started) => {
                    let ended: f64 = ["succeeded", "failed", "interrupted", "lost"]
                        .iter()
                        .map(|key| n(group, key))
                        .sum();
                    locale((started - ended).max(0.0))
                }
                None => style.dim(NOT_MEASURED),
            };
            vec![
                key_text(group, "key"),
                count(style, group, "started"),
                count(style, group, "succeeded"),
                count(style, group, "failed"),
                count(style, group, "interrupted"),
                count(style, group, "lost"),
                running,
                rate(style, group, "successRate"),
                duration(style, group, "medianDurationMs"),
            ]
        })
    })
}

/// A group's name: its label when Gateway sent one, else its key.
fn agent_name(group: &Value) -> String {
    s_nonempty(group, "label").map_or_else(|| key_text(group, "key"), String::from)
}

/// Pull requests that `nexus claude` sessions reported, with the lines the Nexus GitHub App measured.
fn pull_request_section(style: &Style, read: &Read) -> Vec<String> {
    let mut lines = vec![style.bold("Pull requests")];
    let Some(body) = read.value() else {
        lines.extend(read.missing_text(style));
        return lines;
    };
    let totals = body.get("totals").cloned().unwrap_or(Value::Null);
    let merged = match n_opt(&totals, "measured") {
        Some(measured) => format!(
            "{}{}",
            count(style, &totals, "merged"),
            style.dim(&format!(" of {} with GitHub figures", locale(measured)))
        ),
        None => count(style, &totals, "merged"),
    };
    lines.extend(pairs(
        style,
        &[
            kv("Pull requests", count(style, &totals, "pullRequests")),
            kv("Merged", merged),
            kv("Lines added", count(style, &totals, "linesAdded")),
            kv("Lines removed", count(style, &totals, "linesRemoved")),
        ],
    ));
    lines.push(String::new());
    let columns = [
        col("Agent"),
        right("Pull requests"),
        right("Merged"),
        right("Lines added"),
        right("Lines removed"),
    ];
    lines.extend(groups_table(
        style,
        body,
        &columns,
        "No pull requests by agent in this span.",
        |group| {
            vec![
                agent_name(group),
                count(style, group, "pullRequests"),
                count(style, group, "merged"),
                count(style, group, "linesAdded"),
                count(style, group, "linesRemoved"),
            ]
        },
    ));
    lines
}

/// Input tokens with the prompt cache's reads and writes; `None` when none of the three was reported.
fn input_tokens(figures: &Value) -> Option<f64> {
    let parts: Vec<f64> = ["inputTokens", "cacheReadTokens", "cacheCreationTokens"]
        .iter()
        .filter_map(|key| n_opt(figures, key))
        .collect();
    (!parts.is_empty()).then(|| parts.iter().sum())
}

fn input_tokens_text(style: &Style, figures: &Value) -> String {
    input_tokens(figures).map_or_else(|| style.dim(NOT_MEASURED), locale)
}

/// A list-price estimate: Gateway's decimal string with a leading `$`, or "Not measured" when nothing was priced.
fn estimate_text(style: &Style, figures: &Value) -> String {
    match figures.get("estimatedCostUsdDecimal") {
        // Shown to the cent, as every other dollar figure; `--json` keeps the decimal as sent.
        Some(Value::String(decimal)) if decimal.parse::<f64>().is_ok() => usd(decimal.parse::<f64>().unwrap_or(0.0)),
        Some(Value::Number(number)) => usd(number.as_f64().unwrap_or(0.0)),
        _ => style.dim(NOT_MEASURED),
    }
}

/// What people ran on their own Claude or ChatGPT plan, as the agents reported it. Gateway never metered these calls.
fn own_plan_section(style: &Style, read: &Read) -> Vec<String> {
    let mut lines = vec![format!(
        "{} {} {}",
        style.bold("Own-plan usage"),
        style.bullet,
        style.dim("reported, not metered")
    )];
    let Some(body) = read.value() else {
        lines.extend(read.missing_text(style));
        return lines;
    };
    let totals = body.get("totals").cloned().unwrap_or(Value::Null);
    lines.extend(pairs(
        style,
        &[
            kv("Calls", count(style, &totals, "calls")),
            kv("Input tokens", input_tokens_text(style, &totals)),
            kv("Output tokens", count(style, &totals, "outputTokens")),
            kv("Estimated cost", estimate_text(style, &totals)),
        ],
    ));
    lines.push(String::new());
    let columns = [
        col("Agent"),
        right("Calls"),
        right("Input tokens"),
        right("Output tokens"),
        right("Estimated cost"),
    ];
    lines.extend(groups_table(
        style,
        body,
        &columns,
        "No own-plan usage by agent in this span.",
        |group| {
            vec![
                agent_name(group),
                count(style, group, "calls"),
                input_tokens_text(style, group),
                count(style, group, "outputTokens"),
                estimate_text(style, group),
            ]
        },
    ));
    lines
}
