//! `nexus analytics cloud`: the Cloud tab of Usage in Nexus UI (`cloud-tab.tsx`, `cloud.ts`). Owners and admins.
//!
//! Five reads, over the same span:
//! - `spend`: `GET /v1/analytics/usage?groupBy=product`. The Overview's report, so the `cloud/compute` group is the
//!   Cloud row, and its series is the spend per day. Its failure alone leaves the spend as "Did not load" and keeps the
//!   rest.
//! - `machines` and `machinesByPerson`: `GET /v1/analytics/cloud` by day and by person. Sessions started, the hours the
//!   machines ran, and the plan's cloud hours.
//! - `spendByPerson` and `spendByTeam`: `GET /v1/analytics/usage?product=cloud/compute` by person and by team. They
//!   count only when the body names `"product": "cloud/compute"`: a Gateway that ignores the filter would pass off every
//!   product's spend as cloud spend. The `product` filter's contract is still moving; this reads it as the web app
//!   reads it today. `--json` holds them to it too: a body that does not name the product is `null` there.
//!
//! A 403 from any of the five reads is the tab's permission failure (the web's "for owners and admins" state). It fails
//! the verb before anything prints, so a member never reads their own usage spend as the organization's Cloud row. The
//! spend and the machines by day both failing also fail the verb, as the web's error state.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{Read, count, head, read, span_path, table, tiles, unserved_text};
use crate::cli::Cmd;
use crate::error::{Error, Result};
use crate::json::{a, n, n_opt, s, s_nonempty};
use crate::style::{Style, col, iso, js_round, list, locale, parse_ms, right, rows_of, usd};

const USAGE: &str = "/v1/analytics/usage";
const CLOUD: &str = "/v1/analytics/cloud";
pub(super) const EXPORT: &str = "/v1/analytics/cloud/export";
/// The product that cloud machines' spend records: the Overview's Cloud row.
const CLOUD_PRODUCT: &str = "cloud/compute";
/// In the report by team: the calls with no team and no person.
const NO_TEAM_NO_PERSON: &str = "product:cloud/compute";

/// A Gateway that serves the usage report but ignores its `product` filter.
const FILTER_UNSERVED: &str = "This Gateway does not filter spend by product yet.";

struct Reads {
    spend: Read,
    machines: Read,
    machines_by_person: Read,
    spend_by_person: Read,
    spend_by_team: Read,
}

pub fn command(cmd: &Cmd) -> Result<i32> {
    let reads = Reads {
        spend: read(cmd, &span_path(cmd, USAGE, &[("groupBy", "product")])?),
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
    if let Some(error) = tab_failure(&reads) {
        return Err(error);
    }
    if cmd.json {
        return Ok(cmd.print(&json!({
            "spend": reads.spend.json(),
            "machines": reads.machines.json(),
            "machinesByPerson": reads.machines_by_person.json(),
            "spendByPerson": held_to_cloud(&reads.spend_by_person).json(),
            "spendByTeam": held_to_cloud(&reads.spend_by_team).json(),
        })));
    }
    cmd.lines(lines(cmd, &reads));
    Ok(0)
}

/// What fails the verb: a 403 from any read (the role gate), or the spend and the machines by day both failing.
fn tab_failure(reads: &Reads) -> Option<Error> {
    let all = [
        &reads.spend,
        &reads.machines,
        &reads.machines_by_person,
        &reads.spend_by_person,
        &reads.spend_by_team,
    ];
    let forbidden = all.iter().find_map(|one| match one {
        Read::Failed(error) if matches!(**error, Error::Core(ref core) if core.status == 403) => Some(error),
        _ => None,
    });
    if let Some(error) = forbidden {
        return Some((**error).clone());
    }
    match (&reads.spend, &reads.machines) {
        (Read::Failed(error), Read::Failed(_)) => Some((**error).clone()),
        _ => None,
    }
}

fn lines(cmd: &Cmd, reads: &Reads) -> Vec<String> {
    let style = cmd.style;
    let span = reads.spend.value().or(reads.machines.value());
    let mut lines = vec![head(style, "Cloud", span, cmd), String::new()];
    lines.extend(tiles(style, tile_figures(style, reads)));
    for line in [
        why(style, &reads.spend, &unserved_text(USAGE)),
        why(style, &reads.machines, &unserved_text(CLOUD)),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(format!("  {line}"));
    }
    lines.push(String::new());
    let by_day = days(style, reads);
    if !by_day.is_empty() {
        lines.extend(by_day);
        lines.push(String::new());
    }
    lines.extend(people(style, reads));
    lines.push(String::new());
    lines.extend(teams(style, reads));
    lines
}

fn tile_figures(style: &Style, reads: &Reads) -> Vec<(&'static str, Option<String>)> {
    let spend = reads
        .spend
        .figure(style, |report| Some(style.bold(&usd(cloud_spend(report)))));
    let totals = |body: &Value| body.get("totals").cloned().unwrap_or(Value::Null);
    let sessions = reads
        .machines
        .figure(style, |body| count(&totals(body), "sessionsStarted"));
    let hours_used = reads.machines.figure(style, |body| {
        let used = hours(&totals(body), "machineHours")?;
        Some(match plan_note(body) {
            Some(note) => format!("{used} {} {}", style.bullet, style.dim(&note)),
            None => used,
        })
    });
    vec![
        ("Cloud spend", spend),
        ("Sessions started", sessions),
        ("Hours used", hours_used),
    ]
}

/// The tab's table by day, newest first: cloud spend, sessions started and hours used. A day is listed when either
/// series names it. A figure a series leaves out, or sends as `null`, is a gap; the web fills it with 0, and this does
/// not. A real 0 prints as 0.
fn days(style: &Style, reads: &Reads) -> Vec<String> {
    let mut by_day: BTreeMap<&str, (Option<f64>, Option<&Value>)> = BTreeMap::new();
    if let Some(report) = reads.spend.value() {
        for day in a(report, "series") {
            if let Some(key) = s_nonempty(day, "day") {
                by_day.entry(key).or_default().0 = day_spend(day);
            }
        }
    }
    if let Some(body) = reads.machines.value() {
        for day in a(body, "series") {
            if let Some(key) = s_nonempty(day, "day") {
                by_day.entry(key).or_default().1 = Some(day);
            }
        }
    }
    let rows = by_day
        .into_iter()
        .rev()
        .map(|(day, (spend, machines))| {
            let cells = vec![
                spend.map(usd),
                machines.and_then(|figures| count(figures, "sessionsStarted")),
                machines.and_then(|figures| hours(figures, "machineHours")),
            ];
            (day.to_string(), cells)
        })
        .collect();
    let shown = table(
        style,
        &[
            col("Day"),
            right("Spend"),
            right("Sessions started"),
            right("Hours used"),
        ],
        rows,
    );
    if shown.is_empty() {
        return shown;
    }
    let mut lines = vec![style.bold("By day")];
    lines.extend(shown);
    lines
}

/// The Cloud group's spend on one day of the usage report's series: `groupsDecimal` first, else `groups`. `None` when
/// the day names no cloud group.
fn day_spend(day: &Value) -> Option<f64> {
    let decimal = day
        .get("groupsDecimal")
        .and_then(|groups| s(groups, CLOUD_PRODUCT))
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|dollars| dollars.is_finite());
    decimal.or_else(|| day.get("groups").and_then(|groups| n_opt(groups, CLOUD_PRODUCT)))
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
    let mut rows: Vec<(String, Vec<Option<String>>)> = Vec::new();
    let groups = machines.value().map(|body| a(body, "groups")).unwrap_or_default();
    for group in groups {
        let Some(user) = s(group, "userId").filter(|user| !user.is_empty()) else {
            continue;
        };
        let money = spent.iter().find(|entry| s(entry, "key") == Some(user)).copied();
        rest.retain(|entry| s(entry, "key") != Some(user));
        let mut cells = vec![spend_cell(&spend, money)];
        cells.extend([
            count(group, "sessionsStarted"),
            hours(group, "machineHours"),
            hours(group, "planHours"),
        ]);
        rows.push((person_name(user, money), cells));
    }
    rest.sort_by(|x, y| spent_usd(y).total_cmp(&spent_usd(x)));
    for group in rest {
        let user = s(group, "key").unwrap_or_default();
        let mut cells = vec![spend_cell(&spend, Some(group))];
        // Served machines with no row for them: they ran none, as the web counts them.
        cells.extend(match machines {
            Read::Served(_) => [Some("0".to_string()), Some(hours_text(0.0)), Some(hours_text(0.0))],
            _ => [None, None, None],
        });
        rows.push((person_name(user, Some(group)), cells));
    }
    let shown = table(
        style,
        &[
            col("Person"),
            right("Spend"),
            right("Sessions started"),
            right("Hours used"),
            right("Plan hours"),
        ],
        rows,
    );
    if !shown.is_empty() {
        lines.extend(shown);
    } else if spend.value().is_some() || machines.value().is_some() {
        lines.push(style.dim("  No one used Nexus Cloud in this span."));
    }
    for line in [
        why(style, &spend, FILTER_UNSERVED).map(|text| format!("Spend: {text}")),
        why(style, machines, &unserved_text(CLOUD)).map(|text| format!("Sessions and hours: {text}")),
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

/// The read as the tab counts it: a body that does not name the cloud product is not cloud spend. `--json` holds it
/// too: there it is `null`, as for an unserved route.
fn held_to_cloud(read: &Read) -> Read {
    match read {
        Read::Served(body) if s(body, "product") != Some(CLOUD_PRODUCT) => Read::Unserved,
        other => other.clone(),
    }
}

/// Why a read has no body, for a line under the tiles or a table. `unserved` says what a Gateway without it lacks.
fn why(style: &Style, read: &Read, unserved: &str) -> Option<String> {
    match read {
        Read::Served(_) => None,
        Read::Unserved => Some(style.dim(unserved)),
        Read::Failed(_) => read.missing_text(style, ""),
    }
}

/// The spend cell of a person: their cloud spend, $0.00 for a person with machines and no spend; `None` when the
/// spend read gave no body (the note under the table says why).
fn spend_cell(spend: &Read, money: Option<&Value>) -> Option<String> {
    spend.value().map(|_| usd(money.map(spent_usd).unwrap_or(0.0)))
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

/// Hours; `None` when Gateway sent `null` or nothing.
fn hours(value: &Value, key: &str) -> Option<String> {
    n_opt(value, key).map(hours_text)
}

/// The note by Hours used, from the cloud body's `allowance` and `allowanceStatus` (the web's `planNote`). An included
/// allowance is the plan's usage month, which is not the span. With no allowance, only a status that says why gets a
/// note: `not_enabled`, no status or one this verb does not know leave it out.
fn plan_note(usage: &Value) -> Option<String> {
    let Some(plan) = usage.get("allowance").filter(|plan| plan.is_object()) else {
        return match s(usage, "allowanceStatus") {
            Some("no_hours") => Some("the plan includes no cloud hours".into()),
            Some("unavailable") => Some("the plan's cloud hours did not load".into()),
            _ => None,
        };
    };
    let used = hours(plan, "usedHours")?;
    let included = hours(plan, "includedHours")?;
    let resets = s(plan, "resetAt")
        .and_then(month_day)
        .map(|day| format!(", resets {day}"))
        .unwrap_or_default();
    Some(format!("{used} of the plan's {included} used this usage month{resets}"))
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
    fn the_plan_note_names_the_usage_month_and_the_reset_day() {
        let included = json!({
            "allowanceStatus": "included",
            "allowance": { "resetAt": "2026-12-31T23:59:59.000Z", "includedHours": 10, "usedHours": 4.5, "leftHours": 5.5 },
        });
        assert_eq!(
            plan_note(&included).as_deref(),
            Some("4.5 h of the plan's 10 h used this usage month, resets Dec 31")
        );
        let partial = json!({ "allowance": { "includedHours": 10 } });
        assert_eq!(plan_note(&partial), None);
    }

    #[test]
    fn with_no_allowance_the_note_follows_the_status() {
        let note = |status: Option<&str>| {
            let mut body = json!({ "allowance": null });
            if let Some(status) = status {
                body["allowanceStatus"] = json!(status);
            }
            plan_note(&body)
        };
        assert_eq!(
            note(Some("no_hours")).as_deref(),
            Some("the plan includes no cloud hours")
        );
        assert_eq!(
            note(Some("unavailable")).as_deref(),
            Some("the plan's cloud hours did not load")
        );
        assert_eq!(note(Some("not_enabled")), None);
        assert_eq!(note(Some("something_new")), None);
        assert_eq!(note(None), None);
    }

    #[test]
    fn a_days_spend_is_the_cloud_group_or_a_gap() {
        let decimal = json!({ "groups": { "cloud/compute": 1.25 }, "groupsDecimal": { "cloud/compute": "1.500000" } });
        assert_eq!(day_spend(&decimal), Some(1.5));
        assert_eq!(day_spend(&json!({ "groups": { "cloud/compute": 1.25 } })), Some(1.25));
        assert_eq!(
            day_spend(&json!({ "groupsDecimal": { "cloud/compute": "0.000000" } })),
            Some(0.0)
        );
        assert_eq!(day_spend(&json!({ "groups": { "core": 3 } })), None);
        assert_eq!(day_spend(&json!({ "groups": { "cloud/compute": null } })), None);
        assert_eq!(day_spend(&json!({})), None);
    }

    #[test]
    fn a_403_from_any_read_fails_the_tab_and_one_failed_read_does_not() {
        use crate::error::CoreError;
        let failed = |status: u16| {
            Read::Failed(Box::new(Error::Core(Box::new(CoreError {
                status,
                message: "nope".into(),
                code: None,
                interval: None,
                details: None,
            }))))
        };
        let served = || Read::Served(json!({}));
        let reads = |spend: Read, machines: Read, spend_by_team: Read| Reads {
            spend,
            machines,
            machines_by_person: served(),
            spend_by_person: served(),
            spend_by_team,
        };
        assert!(tab_failure(&reads(served(), served(), served())).is_none());
        assert!(tab_failure(&reads(failed(500), served(), served())).is_none());
        assert!(tab_failure(&reads(served(), failed(500), served())).is_none());
        assert!(tab_failure(&reads(failed(500), failed(500), served())).is_some());
        assert!(tab_failure(&reads(served(), failed(403), served())).is_some());
        assert!(tab_failure(&reads(served(), served(), failed(403))).is_some());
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
