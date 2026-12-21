//! `nexus analytics cloud`: the Cloud tab of Usage in Nexus UI (`cloud-tab.tsx`, `cloud.ts`). Owners and admins.
//!
//! Five reads, over the same span:
//! - `spend`: `GET /v1/analytics/usage?groupBy=product`. The Overview's report, so the `cloud/compute` group is the
//!   Cloud row. It is the first read: its failure fails the verb.
//! - `machines` and `machinesByPerson`: `GET /v1/analytics/cloud` by day and by person. Sessions started, the hours the
//!   machines ran, and the plan's cloud hours.
//! - `spendByPerson` and `spendByTeam`: `GET /v1/analytics/usage?product=cloud/compute` by person and by team. They
//!   count only when the body names `"product": "cloud/compute"`: a Gateway that ignores the filter would pass off every
//!   product's spend as cloud spend. The `product` filter's contract is still moving; this reads it as the web app
//!   reads it today.

use serde_json::{Value, json};

use super::{DID_NOT_LOAD, NOT_MEASURED, Read, count, head, read, read_first, span_path};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n, n_opt, s};
use crate::style::{Style, col, iso, js_round, kv, list, locale, pairs, parse_ms, right, rows_of, usd};

const USAGE: &str = "/v1/analytics/usage";
const CLOUD: &str = "/v1/analytics/cloud";
/// The product that cloud machines' spend records: the Overview's Cloud row.
const CLOUD_PRODUCT: &str = "cloud/compute";
/// In the report by team: the calls with no team and no person.
const NO_TEAM_NO_PERSON: &str = "product:cloud/compute";

const USAGE_UNSERVED: &str = "this Gateway does not serve GET /v1/analytics/usage yet.";
const CLOUD_UNSERVED: &str = "this Gateway does not serve GET /v1/analytics/cloud yet.";
const FILTER_UNSERVED: &str = "this Gateway does not filter spend by product yet.";

struct Reads {
    spend: Read,
    machines: Read,
    machines_by_person: Read,
    spend_by_person: Read,
    spend_by_team: Read,
}

pub fn command(cmd: &Cmd) -> Result<i32> {
    let spend = read_first(cmd, &span_path(cmd, USAGE, &[("groupBy", "product")])?)?;
    let reads = Reads {
        spend,
        machines: read(cmd, &span_path(cmd, CLOUD, &[("groupBy", "day")])?),
        machines_by_person: read(cmd, &span_path(cmd, CLOUD, &[("groupBy", "person")])?),
        spend_by_person: read(
            cmd,
            &span_path(cmd, USAGE, &[("product", CLOUD_PRODUCT), ("groupBy", "person")])?,
        ),
        spend_by_team: read(
            cmd,
            &span_path(cmd, USAGE, &[("product", CLOUD_PRODUCT), ("groupBy", "team")])?,
        ),
    };
    if cmd.json {
        return Ok(cmd.print(&json!({
            "spend": reads.spend.json(),
            "machines": reads.machines.json(),
            "machinesByPerson": reads.machines_by_person.json(),
            "spendByPerson": reads.spend_by_person.json(),
            "spendByTeam": reads.spend_by_team.json(),
        })));
    }
    cmd.lines(lines(cmd, &reads));
    Ok(0)
}

fn lines(cmd: &Cmd, reads: &Reads) -> Vec<String> {
    let style = cmd.style;
    let mut lines = vec![head(style, "Cloud", reads.spend.value(), cmd), String::new()];
    lines.extend(pairs(style, &tiles(style, reads)));
    for line in [
        why(style, &reads.spend, USAGE_UNSERVED),
        why(style, &reads.machines, CLOUD_UNSERVED),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(format!("  {line}"));
    }
    lines.push(String::new());
    lines.extend(people(style, reads));
    lines.push(String::new());
    lines.extend(teams(style, reads));
    lines
}

fn tiles(style: &Style, reads: &Reads) -> Vec<(String, String)> {
    let spend = match reads.spend.value() {
        Some(report) => style.bold(&usd(cloud_spend(report))),
        None => gap(style, &reads.spend),
    };
    let (sessions, hours_used) = match reads.machines.value() {
        Some(body) => {
            let totals = body.get("totals").cloned().unwrap_or(Value::Null);
            let note = plan_note(body.get("allowance"));
            (
                count(style, &totals, "sessionsStarted"),
                format!(
                    "{} {} {}",
                    hours(style, &totals, "machineHours"),
                    style.bullet,
                    style.dim(&note)
                ),
            )
        }
        None => (gap(style, &reads.machines), gap(style, &reads.machines)),
    };
    vec![
        kv("Cloud spend", spend),
        kv("Sessions started", sessions),
        kv("Hours used", hours_used),
    ]
}

/// The tab's table by person: the people of both reads. The machines' people come first, most hours first as Gateway
/// sends them, then the people who only have spend, most spend first.
fn people(style: &Style, reads: &Reads) -> Vec<String> {
    let mut lines = vec![style.bold("By person")];
    let machines = &reads.machines_by_person;
    let spend = held_to_cloud(&reads.spend_by_person);
    let spent: Vec<&Value> = spend
        .value()
        .map(|body| a(body, "groups").iter().collect())
        .unwrap_or_default();
    let mut rest = spent.clone();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let groups = machines.value().map(|body| a(body, "groups")).unwrap_or_default();
    for group in groups {
        let Some(user) = s(group, "userId").filter(|user| !user.is_empty()) else {
            continue;
        };
        let money = spent.iter().find(|entry| s(entry, "key") == Some(user)).copied();
        rest.retain(|entry| s(entry, "key") != Some(user));
        let mut row = vec![person_name(user, money), spend_cell(style, &spend, money)];
        row.extend([
            count(style, group, "sessionsStarted"),
            hours(style, group, "machineHours"),
            hours(style, group, "planHours"),
        ]);
        rows.push(row);
    }
    rest.sort_by(|x, y| spent_usd(y).total_cmp(&spent_usd(x)));
    for group in rest {
        let user = s(group, "key").unwrap_or_default();
        let mut row = vec![person_name(user, Some(group)), spend_cell(style, &spend, Some(group))];
        row.extend(match machines {
            Read::Served(_) => ["0".to_string(), hours_text(0.0), hours_text(0.0)],
            other => [gap(style, other), gap(style, other), gap(style, other)],
        });
        rows.push(row);
    }
    if !rows.is_empty() {
        lines.extend(list(
            style,
            &[
                col("Person"),
                right("Spend"),
                right("Sessions started"),
                right("Hours used"),
                right("Plan hours"),
            ],
            rows_of(rows),
            None,
        ));
    } else if spend.value().is_some() || machines.value().is_some() {
        lines.push(style.dim("  No one used Nexus Cloud in this span."));
    }
    for line in [
        why(style, &spend, FILTER_UNSERVED).map(|text| format!("Spend: {text}")),
        why(style, machines, CLOUD_UNSERVED).map(|text| format!("Sessions and hours: {text}")),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(format!("  {line}"));
    }
    lines
}

fn teams(style: &Style, reads: &Reads) -> Vec<String> {
    let mut lines = vec![style.bold("By team")];
    let spend = held_to_cloud(&reads.spend_by_team);
    let Some(body) = spend.value() else {
        lines.extend(why(style, &spend, FILTER_UNSERVED).map(|text| format!("  {text}")));
        return lines;
    };
    let groups = a(body, "groups");
    if groups.is_empty() {
        lines.push(style.dim("  No cloud spend in this span."));
        return lines;
    }
    let rows = groups
        .iter()
        .map(|group| vec![team_name(group), usd(spent_usd(group))])
        .collect::<Vec<Vec<String>>>();
    lines.extend(list(style, &[col("Team"), right("Spend")], rows_of(rows), None));
    lines
}

/// The read as the tab counts it: a body that does not name the cloud product is not cloud spend. `--json` keeps the
/// body as sent.
fn held_to_cloud(read: &Read) -> Read {
    match read {
        Read::Served(body) if s(body, "product") != Some(CLOUD_PRODUCT) => Read::Unserved,
        other => other.clone(),
    }
}

/// A cell for a figure whose read gave no body.
fn gap(style: &Style, read: &Read) -> String {
    match read {
        Read::Failed(_) => style.yellow(DID_NOT_LOAD),
        _ => style.dim(NOT_MEASURED),
    }
}

/// Why a read has no body, for a line under the tiles or a table. `unserved` says what a Gateway without it lacks.
fn why(style: &Style, read: &Read, unserved: &str) -> Option<String> {
    match read {
        Read::Served(_) => None,
        Read::Unserved => Some(style.dim(&format!("{NOT_MEASURED}: {unserved}"))),
        Read::Failed(_) => read.missing_text(style),
    }
}

/// The spend cell of a person: their cloud spend, $0.00 for a person with machines and no spend.
fn spend_cell(style: &Style, spend: &Read, money: Option<&Value>) -> String {
    match spend {
        Read::Served(_) => usd(money.map(spent_usd).unwrap_or(0.0)),
        other => gap(style, other),
    }
}

/// A person's name: the spend report's label, else their id; "No one" for the calls with no person.
fn person_name(user: &str, money: Option<&Value>) -> String {
    if user == "unassigned" {
        return "No one".into();
    }
    money
        .and_then(|group| s(group, "label"))
        .filter(|label| !label.is_empty())
        .unwrap_or(user)
        .to_string()
}

/// A team's name: "No team" for people outside every team, "No team or person" for calls with neither.
fn team_name(group: &Value) -> String {
    match s(group, "key") {
        Some("unassigned") => "No team".into(),
        Some(NO_TEAM_NO_PERSON) => "No team or person".into(),
        key => s(group, "label")
            .filter(|label| !label.is_empty())
            .or(key)
            .unwrap_or("Unknown")
            .to_string(),
    }
}

/// The Cloud row's spend: the `cloud/compute` group, $0 when the report has none.
fn cloud_spend(report: &Value) -> f64 {
    a(report, "groups")
        .iter()
        .find(|group| s(group, "key") == Some(CLOUD_PRODUCT))
        .map(spent_usd)
        .unwrap_or(0.0)
}

/// A group's spend in dollars: `spentUsdDecimal` when it parses, else `spentUsd` (the web's `spentOf`).
fn spent_usd(group: &Value) -> f64 {
    s(group, "spentUsdDecimal")
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|dollars| dollars.is_finite())
        .unwrap_or_else(|| n(group, "spentUsd"))
}

/// Hours to one decimal (`12.5 h`); `<0.1 h` for a sliver.
fn hours_text(hours: f64) -> String {
    if hours > 0.0 && hours < 0.05 {
        return "<0.1 h".into();
    }
    format!("{} h", locale(js_round(hours * 10.0) / 10.0))
}

/// Hours, or "Not measured" when Gateway sent `null` or nothing.
fn hours(style: &Style, value: &Value, key: &str) -> String {
    match n_opt(value, key) {
        Some(hours) => hours_text(hours),
        None => style.dim(NOT_MEASURED),
    }
}

/// The plan's hours, for the note by Hours used.
fn plan_note(allowance: Option<&Value>) -> String {
    let Some(plan) = allowance.filter(|plan| plan.is_object()) else {
        return "the plan includes no cloud hours".into();
    };
    let figure = |key: &str| n_opt(plan, key).map_or_else(|| NOT_MEASURED.to_string(), hours_text);
    let resets = s(plan, "resetAt")
        .and_then(month_day)
        .map(|day| format!(", resets {day}"))
        .unwrap_or_default();
    format!(
        "{} of the plan's {} used{resets}",
        figure("usedHours"),
        figure("includedHours")
    )
}

/// `Jan 1`: the UTC day of an ISO time.
fn month_day(at: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = iso(parse_ms(at)?);
    let month: usize = day.get(5..7)?.parse().ok()?;
    let date: u32 = day.get(8..10)?.parse().ok()?;
    Some(format!("{} {date}", MONTHS.get(month.checked_sub(1)?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_read_to_one_decimal() {
        assert_eq!(hours_text(12.5), "12.5 h");
        assert_eq!(hours_text(3.0), "3 h");
        assert_eq!(hours_text(0.0), "0 h");
        assert_eq!(hours_text(0.03), "<0.1 h");
    }

    #[test]
    fn the_plan_note_names_the_reset_day() {
        let plan =
            json!({ "resetAt": "2026-12-31T23:59:59.000Z", "includedHours": 10, "usedHours": 4.5, "leftHours": 5.5 });
        assert_eq!(plan_note(Some(&plan)), "4.5 h of the plan's 10 h used, resets Dec 31");
        assert_eq!(plan_note(Some(&Value::Null)), "the plan includes no cloud hours");
    }

    #[test]
    fn spend_prefers_the_decimal_string() {
        assert_eq!(
            spent_usd(&json!({ "spentUsd": 1.0, "spentUsdDecimal": "2.500000" })),
            2.5
        );
        assert_eq!(spent_usd(&json!({ "spentUsd": 1.25 })), 1.25);
        assert_eq!(spent_usd(&json!({ "spentUsd": 1.25, "spentUsdDecimal": null })), 1.25);
    }

    #[test]
    fn a_body_that_does_not_name_the_cloud_product_is_not_cloud_spend() {
        let all = Read::Served(json!({ "groups": [] }));
        assert_eq!(held_to_cloud(&all), Read::Unserved);
        let held = Read::Served(json!({ "product": "cloud/compute", "groups": [] }));
        assert_eq!(held_to_cloud(&held), held);
    }
}
