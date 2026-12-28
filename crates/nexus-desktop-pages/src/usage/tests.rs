use super::format::{axis_text, spend_text};
use super::*;
// The gpui_kit glob brings its own `test` macro; this is the standard one.
use core::prelude::v1::test;
use serde_json::json;

fn report() -> Value {
    serde_json::from_str::<Value>(r#"{
        "from": "2026-11-01", "to": "2026-11-03", "groupBy": "team", "scope": "org",
        "totals": {
            "spentUsd": 12.5, "spentUsdDecimal": "12.500000", "calls": 40, "inputTokens": 4100000, "outputTokens": 680000,
            "callsByStatus": { "settled": 38, "failed": 1, "refused": 2, "released": 1 }, "errorRate": 0.073,
            "overspendPrevented": { "calls": 2, "amountUsd": 1.5, "amountUsdDecimal": "1.500000",
                "byLevel": { "organization": { "calls": 0, "amountUsd": 0 }, "team": { "calls": 0, "amountUsd": 0 },
                             "person": { "calls": 2, "amountUsd": 1.5, "amountUsdDecimal": "1.500000" }, "product": { "calls": 0, "amountUsd": 0 } } }
        },
        "groups": [
            { "key": "t1", "label": "Engineering", "share": 0.8, "slug": "eng", "hasChildren": true, "level": "Department",
              "spentUsd": 10, "spentUsdDecimal": "10.000000", "calls": 30, "inputTokens": 1, "outputTokens": 2,
              "callsByStatus": { "settled": 30, "failed": 0, "refused": 0, "released": 0 }, "errorRate": 0 },
            { "key": "unassigned", "label": "No team", "share": 0.2, "spentUsd": 2.5, "calls": 10, "inputTokens": 0, "outputTokens": 0,
              "callsByStatus": { "settled": 10, "failed": 0, "refused": 0, "released": 0 }, "errorRate": null }
        ],
        "series": [
            { "day": "2026-11-01", "spentUsd": 5, "calls": 20, "inputTokens": 0, "outputTokens": 0,
              "callsByStatus": { "settled": 20, "failed": 0, "refused": 0, "released": 0 }, "errorRate": null,
              "groups": { "t1": 4, "unassigned": 1 }, "groupsDecimal": { "t1": "4.000000", "unassigned": "1.000000" } },
            { "day": "2026-11-02", "spentUsd": 0, "spentUsdDecimal": null, "calls": 0, "inputTokens": 0, "outputTokens": 0,
              "callsByStatus": { "settled": 0, "failed": 0, "refused": 0, "released": 0 }, "errorRate": null, "groups": {} }
        ]
    }"#).unwrap()
}

#[test]
fn reads_a_usage_report() {
    let report = Report::parse(&report()).unwrap();
    assert_eq!(report.scope, "org");
    assert_eq!(report.totals.spent, 12.5);
    assert_eq!(report.totals.failed, 1);
    assert_eq!(report.groups.len(), 2);
    assert!(report.groups[0].has_children);
    assert_eq!(report.groups[0].slug.as_deref(), Some("eng"));
    assert_eq!(report.series[0].groups["t1"], 4.);
    assert_eq!(report.active_days(), 1);
    let prevented = report.prevented.unwrap();
    assert_eq!(prevented.levels, vec![("Person", 2, 1.5)]);
    assert_eq!(compact_with_billions(report.totals.input_tokens), "4.1M");
}

#[test]
fn stacks_the_top_groups() {
    let stack = stack_of(&Report::parse(&report()).unwrap());
    assert_eq!(stack.series.len(), 2);
    assert_eq!(stack.series[0].hue, 1);
    assert_eq!(stack.columns[0].values, vec![4., 1.]);
    assert_eq!(stack.max, 5.);
    assert_eq!(axis(1.2), (1.5, [0., 0.5, 1., 1.5]));
}

#[test]
fn reads_spend_budgets_and_calls() {
    let spend = Spend::parse(
        &serde_json::from_str::<Value>(
            r#"{
        "budgetUsd": 100, "budgetUsdDecimal": "100.000000", "spentUsd": 400, "periodSpentUsd": 15.4,
        "periodSpentUsdDecimal": "15.400000", "reservedUsd": 0.5, "remainingUsd": 84.1, "budgetPeriod": "month",
        "resetsAt": "2026-12-01T00:00:00Z", "byProduct": [], "recent": []
    }"#,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(spend.budget, Some(100.));
    assert_eq!(spend.spent, 15.4);
    let member = Spend::parse(&json!({ "remainingUsd": 4, "byProduct": [], "recent": [] })).unwrap();
    assert_eq!(member.budget, None);

    let budgets = Budgets::parse(&serde_json::from_str::<Value>(r#"{
        "period": "2026-11", "periodStart": "2026-11-01T00:00:00Z", "resetsAt": "2026-12-01T00:00:00Z",
        "personDefault": { "monthlyUsd": 5, "monthlyUsdDecimal": "5.000000" }, "scope": "org", "canManage": true, "canGrant": true,
        "people": [
            { "userId": "u1", "email": "a@x.io", "name": "Ana", "role": "owner", "limitUsd": 5, "source": "default",
              "overrideUsd": null, "spentUsd": 4.5, "reservedUsd": 0, "remainingUsd": 0.5, "atLimit": false, "overspendsPrevented": 0 },
            { "userId": "u2", "role": "admin", "limitUsd": null, "source": "none", "overrideUsd": null, "spentUsd": 1,
              "reservedUsd": 0, "remainingUsd": null, "atLimit": false, "overspendsPrevented": 0, "limitManager": true }
        ]
    }"#).unwrap())
    .unwrap();
    assert_eq!(budgets.person_default, Some(5.));
    assert_eq!(budgets.people[0].state(), LimitState::Near);
    assert_eq!(budgets.people[1].state(), LimitState::None);
    assert!(budgets.people[1].limit_manager);
    assert_eq!(month_name(&budgets.period), "November");

    let page = CallPage::parse(&serde_json::from_str::<Value>(r#"{
        "from": "2026-11-01", "to": "2026-11-05", "nextCursor": "abc",
        "calls": [{ "id": "c1", "at": "2026-11-05T10:01:02Z", "status": "refused", "model": "anthropic/claude-opus-5.5",
            "provider": null, "product": "agents", "capability": null, "userId": "u1", "teamId": null,
            "agentSessionId": "s1", "chatSessionId": null, "inputTokens": null, "outputTokens": null, "costUsd": "0.000000",
            "reservedUsd": "0.120000", "reason": "person limit", "overspendLevel": "person", "overspendLimitUsd": "5.000000",
            "overspendAmountUsd": "0.120000", "overspendOverUsd": null, "overspendPeriod": "2026-11", "fundedBy": null }]
    }"#).unwrap())
    .unwrap();
    assert_eq!(page.next_cursor.as_deref(), Some("abc"));
    let call = &page.calls[0];
    assert_eq!(call.state(), "Stopped · person limit");
    let agents = HashMap::from([("s1".to_string(), "codex".to_string())]);
    assert_eq!(call.source(&agents), "Codex");
    assert_eq!(usd_decimal("0.120000"), "$0.12");
    assert_eq!(usd_decimal("0.001234"), "$0.001234");
    assert_eq!(usd_decimal("1234.500000"), "$1,234.50");
}

#[test]
fn reads_adoption_as_counts() {
    let adoption = Adoption::parse(&serde_json::from_str::<Value>(r#"{
        "from": "2026-11-04", "to": "2026-11-05", "scope": "org",
        "days": [
            { "day": "2026-11-04", "people": [{ "userId": "u1", "email": null, "calls": 3 }], "subscription": [],
              "engineers": 1, "products": [{ "product": "agents", "engineers": 1 }] },
            { "day": "2026-11-05", "people": [], "subscription": [{ "userId": "u2", "email": null, "sessions": 1 }],
              "engineers": 2, "products": [{ "product": "chat", "engineers": 1 }, { "product": "core", "engineers": 1 }] }
        ]
    }"#).unwrap())
    .unwrap();
    assert!(adoption.supported);
    assert_eq!(adoption.rows[0].day, "2026-11-05");
    assert_eq!(adoption.rows[0].subscription, 1);
    let slugs: Vec<&str> = adoption.products.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(slugs, vec!["core", "agents", "chat"]);
    assert_eq!(adoption.active_days, 2);
}

#[test]
fn observed_totals_and_legend_match_the_exact_call_amount() {
    let data = json!({
        "totals": {"calls": 11, "spentUsdDecimal": "0.002814"},
        "groups": [{"key": "t1", "spentUsdDecimal": "0.002814"}],
        "series": [{"day": "2026-11-01", "spentUsdDecimal": "0.002814", "groupsDecimal": {"t1": "0.002814"}}]
    });
    let report = Report::parse(&data).unwrap();
    let stack = stack_of(&report);
    for amount in [report.totals.spent, stack.series[0].total, stack.columns[0].total] {
        assert_eq!(spend_text(amount), "$0.002814");
    }
    assert_eq!(cents_signed(-0.002814), "−$0.002814");
    assert_eq!(cents_signed(0.002814), "+$0.002814");
}

#[test]
fn small_spend_keeps_microdollars_but_estimates_do_not_claim_exact_amounts() {
    assert_eq!(spend_text(0.), "$0.00");
    assert_eq!(spend_text(0.000001), "$0.000001");
    assert_eq!(spend_text(0.006), "$0.006");
    assert_eq!(spend_text(0.009999), "$0.009999");
    assert_eq!(projected_text(0.), "$0.00");
    assert_eq!(projected_text(0.000001 / 30.), "<$0.01");
    assert_eq!(projected_text(0.009999), "<$0.01");
    assert_eq!(projected_text(0.01), "$0.01");
    assert_eq!(spend_text(0.01), "$0.01");
    assert_eq!(spend_text(1234.56), "$1,234.56");
}

#[test]
fn overview_uses_the_decimal_total_and_series_without_rounding_the_call() {
    let mut data = report();
    let small = json!({"spentUsd": 0, "spentUsdDecimal": "0.002814", "calls": 11});
    data["totals"] = small.clone();
    data["groups"] = json!([small.clone()]);
    data["groups"][0]["key"] = json!("t1");
    data["groups"][0]["label"] = json!("Team");
    data["series"][0] = small;
    data["series"][0]["day"] = json!("2026-11-01");
    data["series"][0]["groups"] = json!({"t1": 0});
    data["series"][0]["groupsDecimal"] = json!({"t1": "0.002814"});
    let budget = Spend::parse(&json!({
        "periodSpentUsd": 0, "periodSpentUsdDecimal": "0.002814",
        "reservedUsdDecimal": "0.000001", "remainingUsdDecimal": "0.004999"
    }))
    .unwrap();
    assert_eq!(budget.spent, 0.002814);
    assert_eq!(spend_text(budget.spent), "$0.002814");
    assert_eq!(spend_text(budget.reserved), "$0.000001");
    assert_eq!(spend_text(budget.remaining), "$0.004999");
    let report = Report::parse(&data).unwrap();
    let stack = stack_of(&report);
    assert_eq!(report.totals.calls, 11);
    assert_eq!(report.totals.spent, 0.002814);
    assert_eq!(stack.columns[0].values[0], 0.002814);
    assert_eq!(spend_text(stack.series[0].total), usd_decimal("0.002814"));
}

#[test]
fn signed_sub_cent_threshold_tolerates_decimal_subtraction() {
    assert_eq!(cents_signed(0.03 - 0.02), "+$0.01");
    assert_eq!(cents_signed(0.02 - 0.03), "−$0.01");
    assert_eq!(cents_signed(100.01 - 100.), "+$0.01");
    assert_eq!(cents_signed(100. - 99.990001), "+$0.009999");
    assert_eq!(cents_signed(100_000.03 - 100_000.02), "+$0.01");
    assert_eq!(cents_signed(100_000.02 - 100_000.03), "−$0.01");
    assert_eq!(cents_signed(100_000.03 - 100_000.020001), "+$0.009999");
}

#[test]
fn movers_include_a_one_cent_rise() {
    let report = |spent: f64| {
        Report::parse(&json!({
            "totals": {},
            "groups": [{ "key": "t1", "label": "Engineering", "spentUsd": spent }]
        }))
        .unwrap()
    };
    let now = report(0.03);
    let before = report(0.02);
    let moved = movers(&[("Team", &now, &before)]);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].0, "Engineering");
    assert_eq!(moved[0].1, "Team");
    assert_eq!(moved[0].2, 0.01);
}

#[test]
fn small_other_series_omits_empty_days_but_keeps_one_microdollar() {
    let mut data = report();
    data["groups"] = json!([
        {"key":"a", "spentUsdDecimal":"1.400000"}, {"key":"b", "spentUsdDecimal":"0.200000"},
        {"key":"c", "spentUsdDecimal":"0.000002"}, {"key":"d", "spentUsdDecimal":"0.000001"}
    ]);
    data["series"] = json!([
        {"day":"2026-11-01", "spentUsdDecimal":"0.800000", "groupsDecimal":{"a":"0.700000","b":"0.100000"}},
        {"day":"2026-11-02", "spentUsdDecimal":"0.800003", "groupsDecimal":{"a":"0.700000","b":"0.100000","c":"0.000002","d":"0.000001"}}
    ]);
    let stack = stack_of(&Report::parse(&data).unwrap());
    assert_eq!(stack.series[3].label, "Other");
    assert_eq!(stack.columns[0].values[3], 0.);
    assert_eq!(stack.columns[1].values[3], 0.000001);
    assert_eq!(spend_text(stack.series[3].total), "$0.000001");
}

#[test]
fn signed_sub_cent_adjustments_keep_their_sign() {
    assert_eq!(cents_signed(0.0), "$0.00");
    assert_eq!(cents_signed(0.004), "+$0.004");
    assert_eq!(cents_signed(0.006), "+$0.006");
    assert_eq!(cents_signed(0.01), "+$0.01");
    assert_eq!(cents_signed(-0.004), "−$0.004");
    assert_eq!(cents_signed(-0.006), "−$0.006");
    assert_eq!(cents_signed(-0.01), "−$0.01");
    assert_eq!(cents_signed(1.25), "+$1.25");
}

#[test]
fn small_chart_ticks_have_distinct_labels() {
    let (top, ticks) = axis(0.002814);
    let labels = ticks.map(|tick| axis_text(tick, top));
    assert_eq!(labels, ["$0.00", "$0.001", "$0.002", "$0.003"]);

    let (top, ticks) = axis(0.015);
    let labels = ticks.map(|tick| axis_text(tick, top));
    assert_eq!(labels, ["$0.00", "$0.005", "$0.01", "$0.015"]);

    let (top, ticks) = axis(0.007);
    assert_eq!(
        ticks.map(|tick| axis_text(tick, top)),
        ["$0.00", "$0.0025", "$0.005", "$0.0075"]
    );
    let (top, ticks) = axis(0.000001);
    assert_eq!(
        ticks.map(|tick| axis_text(tick, top)),
        ["$0.00", "$0.0000005", "$0.000001", "$0.0000015"]
    );
    let (top, ticks) = axis(1e-14);
    let labels = ticks.map(|tick| axis_text(tick, top));
    assert!(labels.windows(2).all(|pair| pair[0] != pair[1]));
    assert!(labels.iter().all(|label| label.len() <= 12));
    assert_eq!(axis_text(0.5, 1.5), "$0.50");
    assert_eq!(axis_text(5., 15.), "$5");
}

#[test]
fn money_dates_and_amounts() {
    assert_eq!(cents(1234.5), "$1,234.50");
    assert_eq!(cents(-0.314), "−$0.31");
    assert_eq!(budget_text(100.), "$100");
    assert_eq!(share_percent(0.004), "0.4%");
    assert_eq!(iso_day(day_number("2026-11-05").unwrap()), "2026-11-05");
    assert_eq!(iso_day(0), "1970-01-01");
    assert_eq!(long_date("2026-11-05"), "Thu, Nov 5");
    let s = span(7, day_number("2026-11-05").unwrap());
    assert_eq!(
        (s.from.as_str(), s.previous_to.as_str(), s.previous_from.as_str()),
        ("2026-10-30", "2026-10-29", "2026-10-23")
    );
    assert_eq!(parse_usd("$1,200.5").as_deref(), Some("1200.50"));
    assert_eq!(parse_usd("8").as_deref(), Some("8.00"));
    assert_eq!(parse_usd("8.123"), None);
    assert_eq!(parse_usd("abc"), None);
    assert_eq!(query(&[("a", "x y"), ("b", "")]), "?a=x%20y");
    assert!(is_refusal("only the org's owners or admins can manage budgets"));
}

#[test]
fn this_month_compares_against_the_same_days_of_last_month() {
    let day = |iso: &str| day_number(iso).unwrap();
    let s = Range::Month.span(day("2026-11-18"));
    assert_eq!(
        (
            s.from.as_str(),
            s.to.as_str(),
            s.previous_from.as_str(),
            s.previous_to.as_str()
        ),
        ("2026-11-01", "2026-11-18", "2026-10-01", "2026-10-18")
    );
    assert_eq!(s.days(), 18);
    assert_eq!(s.versus(), "vs. Oct 1 – Oct 18");
    // March 31 compares against all of February, not past its end.
    let march = Range::Month.span(day("2026-03-31"));
    assert_eq!(
        (march.previous_from.as_str(), march.previous_to.as_str()),
        ("2026-02-01", "2026-02-28")
    );
    // January compares against December of the year before.
    let january = Range::Month.span(day("2027-01-05"));
    assert_eq!(january.previous_from, "2026-12-01");
    assert_eq!(Range::Last(7).span(day("2026-11-05")), span(7, day("2026-11-05")));
    assert_eq!(Range::Month.label(), "This month");
    assert_eq!(Range::Last(30).label(), "30d");
}

#[test]
fn the_rest_of_the_month_ends_on_its_last_day() {
    let rest = rest_of_month(day_number("2026-11-28").unwrap());
    assert_eq!(rest, vec!["2026-11-29", "2026-11-30"]);
    assert!(rest_of_month(day_number("2026-11-30").unwrap()).is_empty());
    assert_eq!(rest_of_month(day_number("2026-02-01").unwrap()).len(), 27);
}

#[test]
fn people_filters_and_initials() {
    let person = |source: &str, limit: Option<f64>, spent: f64, at_limit: bool| Person {
        user_id: "u".into(),
        email: None,
        name: None,
        role: "member".into(),
        limit,
        source: source.into(),
        spent,
        reserved: 0.,
        remaining: None,
        at_limit,
        limit_manager: false,
    };
    let own = person("override", Some(10.), 1., false);
    let near = person("default", Some(10.), 9., false);
    let at = person("default", Some(10.), 10., true);
    assert!(LimitFilter::Own.keeps(&own) && !LimitFilter::Own.keeps(&near));
    assert!(LimitFilter::Near.keeps(&near) && !LimitFilter::Near.keeps(&at));
    assert!(LimitFilter::At.keeps(&at));
    assert!(LimitFilter::All.keeps(&own));
    assert_eq!(parts::initials("Ana Ruiz"), "AR");
    assert_eq!(parts::initials("ana@x.io"), "A");
    assert_eq!(parts::initials("leo"), "L");
    assert_eq!(parts::initials(""), "");
}

#[test]
fn paces_the_month() {
    let spend = Spend {
        budget: Some(100.),
        spent: 50.,
        reserved: 0.,
        remaining: 50.,
        period: Some("month".into()),
        resets_at: Some("2026-12-01T00:00:00Z".into()),
    };
    let now = chrono_lite::parse("2026-11-11T00:00:00Z").unwrap();
    let (projected, last, verdict) = budget_pace(&spend, now).unwrap();
    assert_eq!(projected, 150.);
    assert_eq!(last, "2026-11-30");
    assert_eq!(verdict, "over");
}

/// Overview and Limits name the budget's own period: a weekly budget's $15 is never "this month" or "a month", and
/// its meter starts on the week's first day, not the month's.
#[test]
fn the_budget_period_names_overview_and_limits() {
    let today = 20_808; // 2026-12-21
    for (period, resets, spent, per, stop, start) in [
        (
            json!("day"),
            json!("2026-12-22T00:00:00Z"),
            "Spent today",
            "a day",
            "day's spend",
            "2026-12-21",
        ),
        (
            json!("week"),
            json!("2026-12-28T00:00:00Z"),
            "Spent this week",
            "a week",
            "week's spend",
            "2026-12-21",
        ),
        (
            json!("month"),
            json!("2027-01-01T00:00:00Z"),
            "Spent this month",
            "a month",
            "month's spend",
            "2026-12-01",
        ),
        // An older Gateway sends no period: the month, as before.
        (
            Value::Null,
            Value::Null,
            "Spent this month",
            "a month",
            "month's spend",
            "2026-12-01",
        ),
    ] {
        let spend = Spend::parse(&json!({
            "budgetUsd": 100, "periodSpentUsd": 15, "reservedUsd": 0, "remainingUsd": 85,
            "budgetPeriod": period, "resetsAt": resets
        }))
        .unwrap();
        let words = spend.budget_period();
        assert_eq!((words.spent_label(), words.per()), (spent, per), "{period}");
        assert!(words.stop_line().contains(stop), "{period}");
        assert_eq!(iso_day(spend.period_start(today)), start, "{period}");
    }
}

/// "Active people" counts who started a session, not who spent: two people ran sessions, one on their own plan with
/// $0 metered, and both count.
#[test]
fn active_people_count_sessions_not_spend() {
    let sessions = |scope: &str, people: Value| {
        let totals =
            json!({ "started": 3, "succeeded": 2, "failed": 0, "interrupted": 0, "lost": 0, "people": people });
        Load::Ready(Some(
            SessionStats::parse(&json!({ "scope": scope, "totals": totals, "groups": [], "series": [] })).unwrap(),
        ))
    };
    assert_eq!(active_people(&sessions("org", json!(2))).as_deref(), Some("2"));
    // No count from an older Gateway, a member's own sessions, an unserved route or a failed read: the figure leaves
    // the board.
    assert_eq!(active_people(&sessions("org", Value::Null)), None);
    assert_eq!(active_people(&sessions("member", json!(1))), None);
    assert_eq!(active_people(&Load::Ready(None)), None);
    assert_eq!(active_people(&Load::Failed("timed out".into())), None);
}
