//! `nexus analytics coding-agents`: Usage › Coding agents (`coding-agents-tab.tsx`). Sessions and their outcomes by agent
//! and by access route, pull requests and lines per agent, and own-plan usage, which is reported, not metered.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{Read, count, duration, head, key_text, rate, read, read_first, span_path, table, tiles, unserved_text};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n, n_opt, s, s_nonempty};
use crate::style::{Column, Style, col, locale, right, usd};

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
        lines.extend(sessions.missing_text(style, SESSIONS));
        cmd.lines(lines);
        return Ok(0);
    };
    let engineers = adoption.figure(style, |body| Some(locale(active_engineers(body) as f64)));
    lines.extend(tiles(
        style,
        vec![
            ("Sessions", count(&totals, "started")),
            ("Success rate", rate(&totals, "successRate")),
            ("Median duration", duration(&totals, "medianDurationMs")),
            ("Active engineers", engineers),
        ],
    ));
    if adoption == Read::Unserved {
        lines.push(format!("  {}", style.dim(&unserved_text(ADOPTION))));
    }
    let mut sections: Vec<Vec<String>> = Vec::new();
    if n_opt(&totals, "started") == Some(0.0) {
        sections.push(vec![style.dim("No agent sessions in this span.")]);
    } else {
        sections.push(outcomes(style, "By agent", "Agent", &by_agent));
        sections.push(outcomes(style, "By access route", "Access route", &by_route));
    }
    sections.push(pull_request_section(style, &pull_requests));
    sections.push(own_plan_section(style, &own_plan));
    for section in sections.into_iter().filter(|section| !section.is_empty()) {
        lines.push(String::new());
        lines.extend(section);
    }
    cmd.lines(lines);
    Ok(0)
}

/// The distinct people with an agent session on any day, on either route.
fn active_engineers(body: &Value) -> usize {
    let mut people: HashSet<&str> = HashSet::new();
    for day in a(body, "days") {
        for route in ["people", "subscription"] {
            people.extend(a(day, route).iter().filter_map(|person| s(person, "userId")));
        }
    }
    people.len()
}

/// A title, then what `body` gives, or why there is no body. A served body with nothing to show leaves no section.
fn section(
    style: &Style,
    title: String,
    read: &Read,
    route: &str,
    body_lines: impl FnOnce(&Value) -> Vec<String>,
) -> Vec<String> {
    let shown = match read.value() {
        Some(body) => body_lines(body),
        None => read.missing_text(style, route).into_iter().collect(),
    };
    if shown.is_empty() {
        return shown;
    }
    let mut lines = vec![title];
    lines.extend(shown);
    lines
}

/// The body's groups as a table; a dim note when Gateway sent no group.
fn groups_table(
    style: &Style,
    body: &Value,
    columns: &[Column],
    note: &str,
    row: impl Fn(&Value) -> (String, Vec<Option<String>>),
) -> Vec<String> {
    let groups = a(body, "groups");
    if groups.is_empty() {
        return vec![style.dim(note)];
    }
    table(style, columns, groups.iter().map(row).collect())
}

/// Sessions by one key and their outcomes. Running: started, with no outcome yet.
fn outcomes(style: &Style, title: &str, key: &str, read: &Read) -> Vec<String> {
    section(style, style.bold(title), read, SESSIONS, |body| {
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
        groups_table(style, body, &columns, "No sessions in this breakdown.", |group| {
            let running = n_opt(group, "started").map(|started| {
                let ended: f64 = ["succeeded", "failed", "interrupted", "lost"]
                    .iter()
                    .map(|key| n(group, key))
                    .sum();
                locale((started - ended).max(0.0))
            });
            (
                key_text(group, "key"),
                vec![
                    count(group, "started"),
                    count(group, "succeeded"),
                    count(group, "failed"),
                    count(group, "interrupted"),
                    count(group, "lost"),
                    running,
                    rate(group, "successRate"),
                    duration(group, "medianDurationMs"),
                ],
            )
        })
    })
}

/// A group's name: its label when Gateway sent one, else its key.
fn agent_name(group: &Value) -> String {
    s_nonempty(group, "label").map_or_else(|| key_text(group, "key"), String::from)
}

/// Tiles and a table by agent; nothing when neither has a figure.
fn tiles_and_table(tile_lines: Vec<String>, table_lines: Vec<String>) -> Vec<String> {
    let mut lines = tile_lines;
    if !lines.is_empty() && !table_lines.is_empty() {
        lines.push(String::new());
    }
    lines.extend(table_lines);
    lines
}

/// Pull requests that `nexus claude` sessions reported, with the lines the Nexus GitHub App measured.
fn pull_request_section(style: &Style, read: &Read) -> Vec<String> {
    section(style, style.bold("Pull requests"), read, PULL_REQUESTS, |body| {
        let totals = body.get("totals").cloned().unwrap_or(Value::Null);
        // Merged counts only the pull requests with GitHub figures: the tile says of how many.
        let merged = count(&totals, "merged").map(|merged| match n_opt(&totals, "measured") {
            Some(measured) => format!(
                "{merged}{}",
                style.dim(&format!(" of {} with GitHub figures", locale(measured)))
            ),
            None => merged,
        });
        let tile_lines = tiles(
            style,
            vec![
                ("Pull requests", count(&totals, "pullRequests")),
                ("Merged", merged),
                ("Lines added", count(&totals, "linesAdded")),
                ("Lines removed", count(&totals, "linesRemoved")),
            ],
        );
        let columns = [
            col("Agent"),
            right("Pull requests"),
            right("Merged"),
            right("Lines added"),
            right("Lines removed"),
        ];
        let table_lines = groups_table(
            style,
            body,
            &columns,
            "No pull requests by agent in this span.",
            |group| {
                (
                    agent_name(group),
                    vec![
                        count(group, "pullRequests"),
                        count(group, "merged"),
                        count(group, "linesAdded"),
                        count(group, "linesRemoved"),
                    ],
                )
            },
        );
        if tile_lines.is_empty() {
            return Vec::new();
        }
        tiles_and_table(tile_lines, table_lines)
    })
}

/// Input tokens with the prompt cache's reads and writes; `None` when none of the three was reported.
fn input_tokens(figures: &Value) -> Option<String> {
    let parts: Vec<f64> = ["inputTokens", "cacheReadTokens", "cacheCreationTokens"]
        .iter()
        .filter_map(|key| n_opt(figures, key))
        .collect();
    (!parts.is_empty()).then(|| locale(parts.iter().sum()))
}

/// A list-price estimate to the cent; `None` when nothing was priced. `--json` keeps the decimal as sent.
fn estimate(figures: &Value) -> Option<String> {
    match figures.get("estimatedCostUsdDecimal") {
        Some(Value::String(decimal)) => decimal.parse::<f64>().ok().map(usd),
        Some(Value::Number(number)) => number.as_f64().map(usd),
        _ => None,
    }
}

/// What people ran on their own Claude or ChatGPT plan, as the agents reported it. Gateway never metered these calls.
fn own_plan_section(style: &Style, read: &Read) -> Vec<String> {
    let title = format!(
        "{} {} {}",
        style.bold("Own-plan usage"),
        style.bullet,
        style.dim("reported, not metered")
    );
    section(style, title, read, OWN_PLAN, |body| {
        let totals = body.get("totals").cloned().unwrap_or(Value::Null);
        let tile_lines = tiles(
            style,
            vec![
                ("Calls", count(&totals, "calls")),
                ("Input tokens", input_tokens(&totals)),
                ("Output tokens", count(&totals, "outputTokens")),
                ("Estimated cost", estimate(&totals)),
            ],
        );
        let columns = [
            col("Agent"),
            right("Calls"),
            right("Input tokens"),
            right("Output tokens"),
            right("Estimated cost"),
        ];
        let table_lines = groups_table(
            style,
            body,
            &columns,
            "No own-plan usage by agent in this span.",
            |group| {
                (
                    agent_name(group),
                    vec![
                        count(group, "calls"),
                        input_tokens(group),
                        count(group, "outputTokens"),
                        estimate(group),
                    ],
                )
            },
        );
        if tile_lines.is_empty() {
            return Vec::new();
        }
        tiles_and_table(tile_lines, table_lines)
    })
}
