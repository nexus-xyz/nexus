//! `nexus analytics coding-agents` and `nexus analytics adoption` against a stand-in Gateway: the paths each verb reads,
//! the figures it prints, and what it says for a figure, a read or a route that Gateway does not give.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use nexus_cli::{Capture, Captured, Context, run_cli};
use serde_json::{Value, json};

const SESSIONS: &str = "/v1/analytics/agents/sessions";
const PULL_REQUESTS: &str = "/v1/analytics/agents/pull-requests";
const SUBSCRIPTION: &str = "/v1/analytics/agents/subscription";
const ADOPTION: &str = "/v1/analytics/agents";
const FROM: &str = "2026-10-01";
const TO: &str = "2026-10-28";

/// What the stand-in Gateway answers for a path, and for a query that holds `query`. The first match wins; no match is
/// a 404, as a Gateway that does not serve the route answers.
#[derive(Clone)]
struct Answer {
    path: &'static str,
    query: Option<&'static str>,
    status: u16,
    body: Value,
}

fn ok(path: &'static str, query: Option<&'static str>, body: Value) -> Answer {
    Answer {
        path,
        query,
        status: 200,
        body,
    }
}

fn boom(path: &'static str, query: Option<&'static str>) -> Answer {
    Answer {
        path,
        query,
        status: 500,
        body: json!({ "error": { "message": "boom", "type": "internal_error" } }),
    }
}

/// `answers` with `answer` ahead of them, so it wins.
fn with(mut answers: Vec<Answer>, answer: Answer) -> Vec<Answer> {
    answers.insert(0, answer);
    answers
}

/// `answers` without the route: a 404.
fn without(mut answers: Vec<Answer>, path: &str, query: Option<&str>) -> Vec<Answer> {
    answers.retain(|answer| !(answer.path == path && query.is_none_or(|query| answer.query == Some(query))));
    answers
}

fn respond(answers: &[Answer], path: &str, query: &str) -> Response {
    let hit = answers
        .iter()
        .find(|answer| answer.path == path && answer.query.is_none_or(|wanted| query.contains(wanted)));
    let (status, body) = match hit {
        Some(answer) => (answer.status, answer.body.clone()),
        None => (
            404,
            json!({ "error": { "message": "no such endpoint", "type": "not_found" } }),
        ),
    };
    (StatusCode::from_u16(status).expect("status"), axum::Json(body)).into_response()
}

fn gateway(answers: Vec<Answer>) -> (String, Arc<Mutex<Vec<String>>>) {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let answers = Arc::new(answers);
    let (ready, port) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let app = Router::new().fallback(move |request: Request| {
                let log = log.clone();
                let answers = answers.clone();
                async move {
                    let uri = request.uri().clone();
                    log.lock()
                        .expect("log")
                        .push(uri.path_and_query().map(|p| p.to_string()).unwrap_or_default());
                    respond(&answers, uri.path(), uri.query().unwrap_or(""))
                }
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
            ready.send(listener.local_addr().expect("addr").port()).expect("ready");
            axum::serve(listener, app).await.expect("serve");
        });
    });
    let port = port.recv().expect("port");
    (format!("http://127.0.0.1:{port}"), seen)
}

struct Run {
    code: i32,
    out: String,
    err: String,
    seen: Vec<String>,
}

fn run(argv: &[&str], answers: Vec<Answer>) -> Run {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "nexus-analytics-agents-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let (url, seen) = gateway(answers);
    std::fs::create_dir_all(&dir).expect("dir");
    let config_path = dir.join("config.json");
    std::fs::write(
        &config_path,
        json!({ "url": url, "apiKey": "nx_0123456789abcdef", "kind": "api" }).to_string(),
    )
    .expect("config");
    let capture = Capture(std::rc::Rc::new(Captured::default()));
    let ctx = Context {
        config_path,
        io: Box::new(capture.clone()),
        color: false,
        env: HashMap::new(),
        poll_ms: Some(0),
        hostname: None,
        cwd: dir,
        interactive: false,
        exe_path: None,
        columns: None,
        picker: false,
    };
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let code = run_cli(&argv, &ctx);
    let seen = seen.lock().expect("seen").clone();
    Run {
        code,
        out: capture.0.out.borrow().join("\n"),
        err: capture.0.err.borrow().join("\n"),
        seen,
    }
}

// What Gateway answers.

fn counts(
    started: u64,
    succeeded: u64,
    failed: u64,
    interrupted: u64,
    lost: u64,
    rate: Option<f64>,
    median: Option<u64>,
) -> Value {
    json!({
        "started": started, "succeeded": succeeded, "failed": failed, "interrupted": interrupted, "lost": lost,
        "successRate": rate, "medianDurationMs": median, "p90DurationMs": median,
    })
}

fn keyed(key: &str, figures: Value) -> Value {
    let mut group = figures;
    group["key"] = json!(key);
    group
}

fn sessions(group_by: &str, totals: Value, groups: Vec<Value>) -> Value {
    json!({
        "from": FROM, "to": TO, "scope": "org", "approximate": true, "groupBy": group_by,
        "totals": totals, "groups": groups, "series": [],
    })
}

/// 0.875 of the sessions that ended succeeded, and the median is 12 minutes.
fn totals() -> Value {
    counts(16, 5, 3, 1, 0, Some(0.875), Some(720_000))
}

fn by_day() -> Value {
    sessions(
        "day",
        totals(),
        vec![
            keyed("2026-10-26", counts(6, 2, 1, 0, 0, Some(0.5), Some(600_000))),
            keyed("2026-10-27", counts(10, 3, 2, 1, 0, Some(0.5), Some(840_000))),
        ],
    )
}

/// Claude has 7 running (12 started, 3 + 1 + 1 ended); Codex has none.
fn by_agent() -> Value {
    sessions(
        "agent",
        totals(),
        vec![
            keyed("claude", counts(12, 3, 1, 1, 0, Some(0.75), Some(600_000))),
            keyed("codex", counts(4, 2, 2, 0, 0, Some(0.5), Some(480_000))),
        ],
    )
}

/// Through Nexus Gateway has 3 running, on their own subscription 4.
fn by_route() -> Value {
    sessions(
        "via",
        totals(),
        vec![
            keyed("nexus", counts(10, 4, 2, 1, 0, Some(0.5), Some(300_000))),
            keyed("subscription", counts(6, 1, 1, 0, 0, Some(0.5), Some(900_000))),
        ],
    )
}

fn pull_requests() -> Value {
    let figures = json!({ "pullRequests": 41, "merged": 30, "measured": 35, "linesAdded": 1840, "linesRemoved": 310 });
    json!({
        "from": FROM, "to": TO, "groupBy": "agent", "totals": figures,
        "groups": [keyed("claude", figures.clone())], "series": [],
    })
}

fn own_plan() -> Value {
    let figures = json!({
        "calls": 120, "inputTokens": 5000, "outputTokens": 800, "cacheReadTokens": 100, "cacheCreationTokens": 0,
        "estimatedCostUsdDecimal": "1.25", "unpricedCalls": 0,
    });
    let mut group = figures.clone();
    group["key"] = json!("claude");
    group["label"] = json!("claude");
    json!({
        "from": FROM, "to": TO, "groupBy": "agent", "scope": "org", "totals": figures,
        "groups": [group], "series": [],
    })
}

/// One day of adoption: the people through Nexus Gateway, and the people on their own subscription only.
fn day(day: &str, engineers: u64, through: &[&str], own: &[&str]) -> Value {
    let products = if engineers > 0 {
        json!([{ "product": "agents", "engineers": engineers }])
    } else {
        json!([])
    };
    let people: Vec<Value> = through
        .iter()
        .map(|id| json!({ "userId": id, "email": format!("{id}@example.com"), "calls": 4 }))
        .collect();
    let subscription: Vec<Value> = own
        .iter()
        .map(|id| json!({ "userId": id, "email": null, "sessions": 2 }))
        .collect();
    json!({ "day": day, "engineers": engineers, "products": products, "people": people, "subscription": subscription })
}

/// Oldest first, as Gateway sends them. Five people in all: Ada is on two days.
fn days() -> Vec<Value> {
    vec![
        day("2026-10-25", 0, &[], &[]),
        day("2026-10-26", 4, &["usr_ada"], &["usr_bob", "usr_eve"]),
        day("2026-10-27", 7, &["usr_ada", "usr_cyd", "usr_dee"], &[]),
    ]
}

fn adoption(scope: &str, days: Vec<Value>) -> Value {
    json!({ "from": FROM, "to": TO, "scope": scope, "days": days })
}

fn served() -> Vec<Answer> {
    vec![
        ok(SESSIONS, Some("groupBy=day"), by_day()),
        ok(SESSIONS, Some("groupBy=agent"), by_agent()),
        ok(SESSIONS, Some("groupBy=via"), by_route()),
        ok(PULL_REQUESTS, Some("groupBy=agent"), pull_requests()),
        ok(SUBSCRIPTION, Some("groupBy=agent"), own_plan()),
        ok(ADOPTION, None, adoption("org", days())),
    ]
}

/// Every read of `coding-agents` after the first: the sessions by agent and by route, the pull requests, the own plan
/// and the adoption.
const SECONDARY: [(&str, Option<&str>); 5] = [
    (SESSIONS, Some("groupBy=agent")),
    (SESSIONS, Some("groupBy=via")),
    (PULL_REQUESTS, Some("groupBy=agent")),
    (SUBSCRIPTION, Some("groupBy=agent")),
    (ADOPTION, None),
];

// Reading what was printed.

/// The lines under the title that starts with `title`, up to the next blank line.
fn section<'a>(out: &'a str, title: &str) -> Vec<&'a str> {
    let all: Vec<&str> = out.lines().collect();
    let start = all
        .iter()
        .position(|line| line.trim_start().starts_with(title))
        .unwrap_or_else(|| panic!("no section {title}:\n{out}"));
    all[start + 1..]
        .iter()
        .copied()
        .take_while(|line| !line.trim().is_empty())
        .collect()
}

/// The first line that holds one of `names`, whatever its case.
fn row_with<'a>(lines: &[&'a str], names: &[&str]) -> &'a str {
    lines
        .iter()
        .copied()
        .find(|line| {
            let line = line.to_lowercase();
            names.iter().any(|name| line.contains(&name.to_lowercase()))
        })
        .unwrap_or_else(|| panic!("no row for {names:?}:\n{}", lines.join("\n")))
}

/// The tile that starts with `label`.
fn tile<'a>(out: &'a str, label: &str) -> &'a str {
    out.lines()
        .find(|line| line.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no tile {label}:\n{out}"))
}

fn has_cell(line: &str, cell: &str) -> bool {
    line.split_whitespace().any(|word| word == cell)
}

fn sorted(mut paths: Vec<String>) -> Vec<String> {
    paths.sort();
    paths
}

/// The span the verbs send with no span flag: the current UTC month, from its 1st to today, as the web's tab.
fn month_query() -> String {
    let today = time::OffsetDateTime::now_utc().date();
    let first = today.replace_day(1).unwrap_or(today);
    format!("from={first}&to={today}")
}

fn span_query() -> String {
    format!("from={FROM}&to={TO}")
}

// coding-agents

#[test]
fn coding_agents_reads_its_six_routes_over_the_span_with_the_sessions_by_day_first() {
    let table = run(&["analytics", "coding-agents", "--from", FROM, "--to", TO], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let span = span_query();
    assert_eq!(table.seen[0], format!("{SESSIONS}?{span}&groupBy=day"));
    assert_eq!(
        sorted(table.seen.clone()),
        sorted(vec![
            format!("{SESSIONS}?{span}&groupBy=day"),
            format!("{SESSIONS}?{span}&groupBy=agent"),
            format!("{SESSIONS}?{span}&groupBy=via"),
            format!("{PULL_REQUESTS}?{span}&groupBy=agent"),
            format!("{SUBSCRIPTION}?{span}&groupBy=agent"),
            format!("{ADOPTION}?{span}"),
        ])
    );
    let head = table.out.lines().next().expect("head");
    assert!(head.to_lowercase().contains("coding agents"), "{head}");
    assert!(head.contains(&format!("{FROM} → {TO}")), "{head}");
}

#[test]
fn coding_agents_sends_the_current_month_when_no_span_is_given() {
    let table = run(&["analytics", "coding-agents"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let month = month_query();
    assert_eq!(table.seen[0], format!("{SESSIONS}?{month}&groupBy=day"));
    assert_eq!(
        sorted(table.seen.clone()),
        sorted(vec![
            format!("{SESSIONS}?{month}&groupBy=day"),
            format!("{SESSIONS}?{month}&groupBy=agent"),
            format!("{SESSIONS}?{month}&groupBy=via"),
            format!("{PULL_REQUESTS}?{month}&groupBy=agent"),
            format!("{SUBSCRIPTION}?{month}&groupBy=agent"),
            format!("{ADOPTION}?{month}"),
        ])
    );
}

#[test]
fn coding_agents_tiles_show_sessions_rate_median_and_the_distinct_active_engineers() {
    let table = run(&["analytics", "coding-agents"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(has_cell(tile(&table.out, "Sessions"), "16"), "{}", table.out);
    assert!(tile(&table.out, "Success rate").contains("87.5%"), "{}", table.out);
    assert!(tile(&table.out, "Median duration").contains("~12 min"), "{}", table.out);
    // Ada, Bob, Cyd, Dee and Eve: through Nexus Gateway or on their own subscription, on any day, each once.
    assert!(has_cell(tile(&table.out, "Active engineers"), "5"), "{}", table.out);
}

#[test]
fn coding_agents_tables_add_a_no_outcome_yet_column_of_started_less_the_outcomes() {
    let table = run(&["analytics", "coding-agents"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let agents = section(&table.out, "By agent");
    assert!(agents[0].contains("No outcome yet"), "{agents:?}");
    // 12 started, 3 succeeded, 1 failed, 1 interrupted, none lost: 7 with no outcome yet. No other figure of the row is 7.
    assert!(has_cell(row_with(&agents, &["claude"]), "7"), "{agents:?}");
    let routes = section(&table.out, "By access route");
    assert!(routes[0].contains("No outcome yet"), "{routes:?}");
    assert!(has_cell(row_with(&routes, &["nexus", "gateway"]), "3"), "{routes:?}");
    assert!(
        has_cell(row_with(&routes, &["subscription", "own plan"]), "4"),
        "{routes:?}"
    );
}

#[test]
fn running_never_goes_below_zero() {
    // A lost session that ends later is counted twice for a while: 1 started, 3 outcomes.
    let over = sessions(
        "agent",
        totals(),
        vec![keyed("claude", counts(1, 1, 1, 1, 0, Some(0.5), None))],
    );
    let table = run(
        &["analytics", "coding-agents"],
        with(served(), ok(SESSIONS, Some("groupBy=agent"), over)),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let agents = section(&table.out, "By agent");
    let line = row_with(&agents, &["claude"]);
    assert!(!line.contains("-1") && !line.contains("-2"), "{line}");
    assert!(has_cell(line, "0"), "{line}");
}

#[test]
fn a_figure_gateway_sends_as_null_stays_out_never_zero() {
    // Three sessions started and none ended: no rate and no duration.
    let open = sessions("day", counts(3, 0, 0, 0, 0, None, None), vec![]);
    let table = run(
        &["analytics", "coding-agents"],
        with(served(), ok(SESSIONS, Some("groupBy=day"), open)),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    // No tile and no column for a figure no one measured: never a 0, never a "Not measured".
    for label in ["Success rate", "Median duration"] {
        let tile = table.out.lines().find(|line| line.trim_start().starts_with(label));
        assert!(tile.is_none(), "{}", table.out);
    }
    assert!(!table.out.contains("Not measured"), "{}", table.out);
    assert!(has_cell(tile(&table.out, "Sessions"), "3"), "{}", table.out);
}

#[test]
fn a_full_answer_prints_no_gap_and_no_failure() {
    let table = run(&["analytics", "coding-agents"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(!table.out.contains("does not serve"), "{}", table.out);
    assert!(!table.out.contains("Did not load"), "{}", table.out);
}

#[test]
fn a_secondary_read_that_is_not_served_says_the_gateway_lacks_it_and_the_verb_succeeds() {
    for (path, query) in SECONDARY {
        let table = run(&["analytics", "coding-agents"], without(served(), path, query));
        assert_eq!(table.code, 0, "{path} {query:?}: {}{}", table.out, table.err);
        assert!(
            table
                .out
                .contains(&format!("This Gateway does not serve GET {path} yet.")),
            "{path} {query:?}: {}",
            table.out
        );
        assert!(!table.out.contains("Not measured"), "{path} {query:?}: {}", table.out);
        assert!(!table.out.contains("Did not load"), "{path} {query:?}: {}", table.out);
    }
}

#[test]
fn a_secondary_read_that_fails_prints_did_not_load_and_the_verb_succeeds() {
    // The adoption read is left out: the web leaves the tile unmeasured when it fails.
    for (path, query) in &SECONDARY[..4] {
        let table = run(&["analytics", "coding-agents"], with(served(), boom(path, *query)));
        assert_eq!(table.code, 0, "{path} {query:?}: {}{}", table.out, table.err);
        assert!(table.out.contains("Did not load"), "{path} {query:?}: {}", table.out);
        assert!(table.out.contains("boom"), "{path} {query:?}: {}", table.out);
    }
}

#[test]
fn a_failed_sessions_read_by_day_fails_the_verb() {
    let table = run(
        &["analytics", "coding-agents"],
        with(served(), boom(SESSIONS, Some("groupBy=day"))),
    );
    assert_ne!(table.code, 0, "{}{}", table.out, table.err);
    assert!(!table.out.contains("Active engineers"), "{}", table.out);
}

#[test]
fn a_gateway_without_the_sessions_route_says_it_does_not_serve_it() {
    let table = run(&["analytics", "coding-agents"], without(served(), SESSIONS, None));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table
            .out
            .contains("This Gateway does not serve GET /v1/analytics/agents/sessions yet."),
        "{}",
        table.out
    );
}

#[test]
fn own_plan_usage_says_reported_not_metered_and_prints_its_estimated_cost() {
    let table = run(&["analytics", "coding-agents"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("reported, not metered"), "{}", table.out);
    assert!(table.out.contains("$1.25"), "{}", table.out);
}

#[test]
fn an_own_plan_with_no_priced_call_leaves_its_cost_out() {
    let mut plan = own_plan();
    plan["totals"]["estimatedCostUsdDecimal"] = Value::Null;
    plan["groups"][0]["estimatedCostUsdDecimal"] = Value::Null;
    let table = run(
        &["analytics", "coding-agents"],
        with(served(), ok(SUBSCRIPTION, Some("groupBy=agent"), plan)),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(!table.out.contains("Estimated cost"), "{}", table.out);
    assert!(!table.out.contains("$0.00"), "{}", table.out);
}

#[test]
fn a_pull_request_figure_gateway_sends_as_null_stays_out() {
    // No pull request has GitHub figures yet: merged and the lines are null, the count is not.
    let mut report = pull_requests();
    for key in ["merged", "measured", "linesAdded", "linesRemoved"] {
        report["totals"][key] = Value::Null;
        report["groups"][0][key] = Value::Null;
    }
    let table = run(
        &["analytics", "coding-agents"],
        with(served(), ok(PULL_REQUESTS, Some("groupBy=agent"), report)),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("41"), "{}", table.out);
    for label in ["Merged", "Lines added", "Lines removed"] {
        assert!(!table.out.contains(label), "{label}: {}", table.out);
    }
}

#[test]
fn coding_agents_json_prints_each_read_by_name_and_null_for_an_unserved_route() {
    let printed = run(
        &["analytics", "coding-agents", "--json"],
        without(served(), PULL_REQUESTS, None),
    );
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    let mut names: Vec<&str> = report.as_object().expect("object").keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(
        names,
        ["adoption", "byAgent", "byRoute", "ownPlan", "pullRequests", "sessions"]
    );
    assert_eq!(report["sessions"], by_day());
    assert_eq!(report["byAgent"], by_agent());
    assert_eq!(report["byRoute"], by_route());
    assert_eq!(report["ownPlan"], own_plan());
    assert_eq!(report["adoption"], adoption("org", days()));
    assert!(report["pullRequests"].is_null(), "{report}");
}

#[test]
fn coding_agents_json_names_the_error_of_a_read_that_failed() {
    let printed = run(
        &["analytics", "coding-agents", "--json"],
        with(served(), boom(SESSIONS, Some("groupBy=via"))),
    );
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report["byRoute"]["error"]["status"], 500, "{report}");
    assert_eq!(report["byRoute"]["error"]["message"], "boom", "{report}");
    assert_eq!(report["byAgent"], by_agent());
}

// adoption

#[test]
fn adoption_reads_one_route_over_the_span() {
    let table = run(&["analytics", "adoption", "--from", FROM, "--to", TO], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert_eq!(table.seen, vec![format!("{ADOPTION}?{}", span_query())]);
    let head = table.out.lines().next().expect("head");
    assert!(head.to_lowercase().contains("adoption"), "{head}");
    assert!(head.contains(&format!("{FROM} → {TO}")), "{head}");
}

#[test]
fn adoption_sends_the_current_month_when_no_span_is_given() {
    let table = run(&["analytics", "adoption"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert_eq!(table.seen, vec![format!("{ADOPTION}?{}", month_query())]);
}

#[test]
fn adoption_leaves_a_route_with_no_list_out_and_counts_only_measured_days() {
    let days = vec![
        json!({ "day": "2026-12-01", "engineers": 2, "products": [{ "product": "core", "engineers": 2 }], "people": [] }),
        json!({ "day": "2026-12-02", "people": [] }),
    ];
    let table = run(
        &["analytics", "adoption", "--from", FROM, "--to", TO],
        vec![ok(ADOPTION, None, adoption("org", days))],
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    // No `subscription` list on either day: the column stays out instead of printing 0.
    assert!(!table.out.contains("Own subscription"), "{}", table.out);
    // One day carries an engineers figure: coverage is out of that day, not the range's two.
    assert!(
        table.out.contains("1 of 1 days with an active engineer"),
        "{}",
        table.out
    );
}

#[test]
fn adoption_rejects_the_report_s_filters() {
    let table = run(&["analytics", "adoption", "--person", "me"], served());
    assert_eq!(table.code, 2, "{}", table.out);
    assert!(table.seen.is_empty(), "{:?}", table.seen);
    assert!(table.err.contains("--person does not apply"), "{}", table.err);
}

#[test]
fn adoption_lists_the_days_newest_first() {
    let table = run(&["analytics", "adoption"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let newest = table.out.find("2026-10-27").expect("2026-10-27");
    let older = table.out.find("2026-10-26").expect("2026-10-26");
    assert!(newest < older, "{}", table.out);
}

#[test]
fn adoption_counts_the_people_through_gateway_and_on_their_own_subscription_apart() {
    let table = run(&["analytics", "adoption"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("Through Gateway"), "{}", table.out);
    assert!(table.out.contains("Own subscription"), "{}", table.out);
    let lines: Vec<&str> = table.out.lines().collect();
    // 27 Oct: three people through Gateway (the day's own figure of engineers is 7), none on their own subscription.
    let latest = row_with(&lines, &["2026-10-27"]);
    assert!(has_cell(latest, "3"), "{latest}");
    // 26 Oct: one person through Gateway, two on their own subscription (the day's figure is 4).
    let earlier = row_with(&lines, &["2026-10-26"]);
    assert!(has_cell(earlier, "1") && has_cell(earlier, "2"), "{earlier}");
}

#[test]
fn adoption_says_how_many_days_had_an_active_engineer() {
    let table = run(&["analytics", "adoption"], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table.out.contains("2 of 3 days with an active engineer"),
        "{}",
        table.out
    );
}

#[test]
fn a_member_is_told_they_see_their_own_adoption() {
    let member = run(
        &["analytics", "adoption"],
        with(served(), ok(ADOPTION, None, adoption("member", days()))),
    );
    assert_eq!(member.code, 0, "{}{}", member.out, member.err);
    assert!(member.out.contains("You see your own adoption."), "{}", member.out);
    let owner = run(&["analytics", "adoption"], served());
    assert!(!owner.out.contains("You see your own adoption."), "{}", owner.out);
}

#[test]
fn a_range_with_no_active_engineer_says_so() {
    let quiet = vec![day("2026-10-26", 0, &[], &[]), day("2026-10-27", 0, &[], &[])];
    let table = run(
        &["analytics", "adoption"],
        with(served(), ok(ADOPTION, None, adoption("org", quiet))),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table.out.contains("No active engineers in this range."),
        "{}",
        table.out
    );
    assert!(!table.out.contains("Did not load"), "{}", table.out);
}

#[test]
fn a_gateway_without_the_adoption_route_says_it_does_not_serve_it() {
    let table = run(&["analytics", "adoption"], without(served(), ADOPTION, None));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table
            .out
            .contains("This Gateway does not serve GET /v1/analytics/agents yet."),
        "{}",
        table.out
    );
    assert!(!table.out.contains("Not measured"), "{}", table.out);
}

#[test]
fn a_failed_adoption_read_fails_the_verb() {
    let table = run(&["analytics", "adoption"], with(served(), boom(ADOPTION, None)));
    assert_ne!(table.code, 0, "{}{}", table.out, table.err);
}

#[test]
fn adoption_json_prints_the_read_as_gateway_sent_it() {
    let printed = run(&["analytics", "adoption", "--json"], served());
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report, json!({ "adoption": adoption("org", days()) }));
}

#[test]
fn adoption_json_is_null_for_a_route_this_gateway_does_not_serve() {
    let printed = run(&["analytics", "adoption", "--json"], without(served(), ADOPTION, None));
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report, json!({ "adoption": null }));
}
