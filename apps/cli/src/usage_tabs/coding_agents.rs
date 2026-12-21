//! `nexus analytics coding-agents`: Usage › Coding agents (`coding-agents-tab.tsx`). Sessions and their outcomes by agent
//! and by access route, pull requests and lines per agent, and own-plan usage, which is reported, not metered.

use std::collections::HashSet;

use serde_json::{Value, json};
use time::OffsetDateTime;

use super::{Read, count, duration, head, key_text, read, read_first, span_path, table, tiles, unserved_text};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n_opt, s, s_nonempty};
use crate::style::{Column, Style, col, js_number, locale, right};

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
    let provisional_from = first_provisional_day();
    let mut lines = vec![head(style, "Coding agents", sessions.value(), cmd), String::new()];
    // The session tiles and the outcome sections need the sessions read; the rest of the tab stands without it.
    let totals = sessions
        .value()
        .map(|body| body.get("totals").cloned().unwrap_or(Value::Null));
    let engineers = adoption.figure(style, |body| Some(locale(active_engineers(body) as f64)));
    let mut entries: Vec<(&str, Option<String>)> = Vec::new();
    if let Some(totals) = &totals {
        let to = sessions
            .value()
            .and_then(|body| s(body, "to"))
            .or_else(|| cmd.flag("to"));
        // No end anywhere: no `--to` was sent, so the span ends on Gateway's default, today.
        let provisional = to.is_none_or(|to| to >= provisional_from.as_str());
        entries.push(("Sessions", count(totals, "started")));
        entries.push(("Success rate", success_rate(style, totals, provisional)));
        entries.push(("Median duration", duration(totals, "medianDurationMs")));
    }
    entries.push(("Active engineers", engineers));
    lines.extend(tiles(style, entries));
    if adoption == Read::Unserved {
        lines.push(format!("  {}", style.dim(&unserved_text(ADOPTION))));
    }
    let mut sections: Vec<Vec<String>> = Vec::new();
    match &totals {
        None => sections.push(sessions.missing_text(style, SESSIONS).into_iter().collect()),
        Some(totals) if n_opt(totals, "started") == Some(0.0) => {
            sections.push(vec![style.dim("No agent sessions in this span.")]);
        }
        Some(_) => {
            sections.push(daily_section(style, &sessions, &provisional_from));
            sections.push(outcomes(style, "By agent", "Agent", &by_agent));
            sections.push(outcomes(style, "By access route", "Access route", &by_route));
        }
    }
    sections.push(pull_request_section(style, &pull_requests));
    sections.push(own_plan_section(style, &own_plan));
    for section in sections.into_iter().filter(|section| !section.is_empty()) {
        if lines.last().is_some_and(|line| !line.is_empty()) {
            lines.push(String::new());
        }
        lines.extend(section);
    }
    cmd.lines(lines);
    Ok(0)
}

/// The first UTC day that can still change: a session quiet for less than 24 hours has no outcome yet, so the days
/// from 24 hours ago on are provisional.
fn first_provisional_day() -> String {
    let day = (OffsetDateTime::now_utc() - time::Duration::hours(24)).date();
    format!("{:04}-{:02}-{:02}", day.year(), u8::from(day.month()), day.day())
}

/// A share from 0 to 1 as a percentage with at most one decimal. It never reads 100% unless it is exactly 1, nor 0%
/// unless it is exactly 0: it keeps the tenth, rounded toward the middle ("99.9%", "0.1%").
fn rate_text(share: f64) -> String {
    // Three decimals first, so float noise (0.995 * 100 = 99.49999...) does not move the tenth.
    let percent = (share * 100_000.0).round() / 1000.0;
    let shown = (percent * 10.0).round() / 10.0;
    let tenths = if shown >= 100.0 && share < 1.0 {
        (percent * 10.0).floor().min(999.0)
    } else if shown <= 0.0 && share > 0.0 {
        (percent * 10.0).ceil().max(1.0)
    } else {
        (shown * 10.0).round()
    };
    format!("{}%", js_number(tenths / 10.0))
}

/// A rate; `None` when Gateway sent `null` or nothing.
fn rate(value: &Value, key: &str) -> Option<String> {
    n_opt(value, key).map(rate_text)
}

/// The success-rate tile: the rate, what it divides by, and "provisional" while the span reaches the last 24 hours.
fn success_rate(style: &Style, totals: &Value, provisional: bool) -> Option<String> {
    let figure = rate(totals, "successRate")?;
    let mut text = format!("{figure}{}", style.dim(" of ended sessions, lost included"));
    if provisional {
        text.push_str(&style.dim(&format!(" {} provisional", style.g.bullet)));
    }
    Some(text)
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

/// The outcomes in the order the tab stacks them.
const OUTCOMES: [&str; 4] = ["succeeded", "failed", "interrupted", "lost"];

/// Succeeded, failed, interrupted and lost, then the sessions with no outcome yet, as the tab shows them: each outcome
/// takes what `started` leaves, in that order, so the excess comes off `lost` first (a lost session that ends later can
/// be counted twice for a while), and what is left has no outcome yet. An outcome Gateway sent as `null` stays a gap;
/// with one gap, or without `started`, "no outcome yet" cannot be told, so it stays a gap too.
fn capped_outcomes(group: &Value) -> [Option<f64>; 5] {
    let mut left = n_opt(group, "started").map(|started| started.max(0.0));
    let mut shown = [None; 5];
    for (slot, key) in shown.iter_mut().zip(OUTCOMES) {
        let Some(value) = n_opt(group, key) else { continue };
        *slot = Some(match left.as_mut() {
            Some(left) => {
                let taken = value.max(0.0).min(*left);
                *left -= taken;
                taken
            }
            None => value,
        });
    }
    if OUTCOMES.iter().all(|key| n_opt(group, key).is_some()) {
        shown[4] = left;
    }
    shown
}

/// The cells after the key: the sessions started, then `capped_outcomes`.
fn session_cells(group: &Value) -> Vec<Option<String>> {
    let mut cells = vec![count(group, "started")];
    cells.extend(capped_outcomes(group).into_iter().map(|value| value.map(locale)));
    cells
}

/// Sessions per day, newest day first. A day from the last 24 hours is marked: its outcomes can still change.
fn daily_section(style: &Style, read: &Read, provisional_from: &str) -> Vec<String> {
    section(style, style.bold("Sessions per day"), read, SESSIONS, |body| {
        let columns = [
            col("Day"),
            right("Sessions"),
            right("Succeeded"),
            right("Failed"),
            right("Interrupted"),
            right("Lost"),
            right("No outcome yet"),
        ];
        let rows = a(body, "series")
            .iter()
            .rev()
            .map(|day| {
                let name = key_text(day, "day");
                let name = if s(day, "day").is_some_and(|day| day >= provisional_from) {
                    format!("{name} {}", style.dim("provisional"))
                } else {
                    name
                };
                (name, session_cells(day))
            })
            .collect();
        table(style, &columns, rows)
    })
}

/// Sessions by one key and their outcomes. No outcome yet: started, still running or quiet for less than 24 hours.
fn outcomes(style: &Style, title: &str, key: &str, read: &Read) -> Vec<String> {
    section(style, style.bold(title), read, SESSIONS, |body| {
        let columns = [
            col(key),
            right("Sessions"),
            right("Succeeded"),
            right("Failed"),
            right("Interrupted"),
            right("Lost"),
            right("No outcome yet"),
            right("Success rate"),
            right("Median"),
        ];
        groups_table(style, body, &columns, "No sessions in this breakdown.", |group| {
            let mut cells = session_cells(group);
            cells.push(rate(group, "successRate"));
            cells.push(duration(group, "medianDurationMs"));
            (key_text(group, "key"), cells)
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

/// A figure that counts only the pull requests with GitHub figures, with how many those are, as the web notes it
/// ("of 35 with GitHub figures"); the figure alone while Gateway leaves `measured` null. `joiner` sets the note apart
/// from a figure that is not a count of pull requests, such as lines.
fn covered(style: &Style, figure: Option<String>, measured: Option<f64>, joiner: &str) -> Option<String> {
    figure.map(|figure| match measured {
        Some(measured) => format!(
            "{figure}{joiner}{}",
            style.dim(&format!("of {} with GitHub figures", locale(measured)))
        ),
        None => figure,
    })
}

/// Pull requests that `nexus claude` sessions reported, with the lines the Nexus GitHub App measured. Merged and the
/// lines count only the pull requests with GitHub figures: each tile says of how many, and the table has a column.
fn pull_request_section(style: &Style, read: &Read) -> Vec<String> {
    section(style, style.bold("Pull requests"), read, PULL_REQUESTS, |body| {
        let totals = body.get("totals").cloned().unwrap_or(Value::Null);
        let measured = n_opt(&totals, "measured");
        let of_lines = format!(" {} ", style.bullet);
        let tile_lines = tiles(
            style,
            vec![
                ("Pull requests", count(&totals, "pullRequests")),
                ("Merged", covered(style, count(&totals, "merged"), measured, " ")),
                (
                    "Lines added",
                    covered(style, count(&totals, "linesAdded"), measured, &of_lines),
                ),
                (
                    "Lines removed",
                    covered(style, count(&totals, "linesRemoved"), measured, &of_lines),
                ),
            ],
        );
        let columns = [
            col("Agent"),
            right("Pull requests"),
            right("With GitHub figures"),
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
                        count(group, "measured"),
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

/// Input tokens with the prompt cache's reads and writes. `None` when `inputTokens` is not reported: the cache's
/// tokens alone are not the input.
fn input_tokens(figures: &Value) -> Option<String> {
    let input = n_opt(figures, "inputTokens")?;
    let cache: f64 = ["cacheReadTokens", "cacheCreationTokens"]
        .iter()
        .filter_map(|key| n_opt(figures, key))
        .sum();
    Some(locale(input + cache))
}

/// A decimal string in US dollars (`"0.012345"`) as money (`"$0.012345"`), from its digits alone: whole cents keep two
/// decimals (`"12.500000"` is `"$12.50"`), a fraction of a cent keeps the digits it has (`"0.001000"` is `"$0.001"`),
/// and the dollars are grouped. A string that is not a decimal is shown as it came.
fn usd_decimal(value: &str) -> String {
    let text = value.trim();
    let (sign, unsigned) = text.strip_prefix('-').map_or(("", text), |rest| ("-", rest));
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction),
        Some(_) => return value.to_string(),
        None => (unsigned, ""),
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) {
        return value.to_string();
    }
    let kept = fraction.trim_end_matches('0');
    let cents = format!("{kept:0<2}");
    let dollars = whole.trim_start_matches('0');
    let dollars = if dollars.is_empty() { "0" } else { dollars };
    let mut grouped = String::new();
    for (index, digit) in dollars.chars().enumerate() {
        if index > 0 && (dollars.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let zero = dollars == "0" && kept.is_empty();
    format!("{}${grouped}.{cents}", if zero { "" } else { sign })
}

/// A list-price estimate as `~$0.012345`, from the exact decimal Gateway sent; `None` when nothing was priced.
/// `--json` keeps the decimal as sent.
fn estimate(figures: &Value) -> Option<String> {
    let decimal = match figures.get("estimatedCostUsdDecimal") {
        Some(Value::String(decimal)) => decimal.clone(),
        Some(Value::Number(number)) => js_number(number.as_f64()?),
        _ => return None,
    };
    Some(format!("~{}", usd_decimal(&decimal)))
}

/// The estimate tile's figure, with what it is at, or how many calls with no list price it leaves out.
fn estimate_tile(style: &Style, totals: &Value) -> Option<String> {
    let estimate = estimate(totals)?;
    let note = match unpriced_calls(totals) {
        Some(unpriced) => format!("{} with no list price left out", calls(unpriced)),
        None => "at list price".to_string(),
    };
    Some(format!("{estimate} {}", style.dim(&note)))
}

/// The calls with no list price, when there are some.
fn unpriced_calls(figures: &Value) -> Option<f64> {
    n_opt(figures, "unpricedCalls").filter(|unpriced| *unpriced > 0.0)
}

fn calls(number: f64) -> String {
    format!("{} {}", locale(number), if number == 1.0 { "call" } else { "calls" })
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
        let estimated = estimate_tile(style, &totals);
        // With no estimate, the calls left out are still worth a tile: the cost is unknown, not nil.
        let left_out = if estimated.is_none() {
            unpriced_calls(&totals).map(|unpriced| format!("{} with no list price", locale(unpriced)))
        } else {
            None
        };
        let tile_lines = tiles(
            style,
            vec![
                ("Calls", count(&totals, "calls")),
                (
                    "Input tokens",
                    input_tokens(&totals).map(|input| format!("{input}{}", style.dim(" with the prompt cache"))),
                ),
                ("Output tokens", count(&totals, "outputTokens")),
                ("Estimated cost", estimated),
                ("Calls left out", left_out),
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
