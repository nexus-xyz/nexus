//! `nexus analytics coding-agents` against a stand-in Gateway, where it follows the Usage › Coding agents tab: the
//! sessions per day, the outcomes taken in order out of `started`, the success rate's rounding and its provisional mark,
//! the coverage of the pull request figures, the own-plan estimate, and a Gateway that does not serve the sessions route.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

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
    body: Value,
}

fn ok(path: &'static str, query: Option<&'static str>, body: Value) -> Answer {
    Answer { path, query, body }
}

/// `answers` with `answer` ahead of them, so it wins.
fn with(mut answers: Vec<Answer>, answer: Answer) -> Vec<Answer> {
    answers.insert(0, answer);
    answers
}

/// `answers` without the route: a 404.
fn without(mut answers: Vec<Answer>, path: &str) -> Vec<Answer> {
    answers.retain(|answer| answer.path != path);
    answers
}

fn respond(answers: &[Answer], path: &str, query: &str) -> Response {
    let hit = answers
        .iter()
        .find(|answer| answer.path == path && answer.query.is_none_or(|wanted| query.contains(wanted)));
    let (status, body) = match hit {
        Some(answer) => (200, answer.body.clone()),
        None => (
            404,
            json!({ "error": { "message": "no such endpoint", "type": "not_found" } }),
        ),
    };
    (StatusCode::from_u16(status).expect("status"), axum::Json(body)).into_response()
}

fn gateway(answers: Vec<Answer>) -> String {
    let answers = Arc::new(answers);
    let (ready, port) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let app = Router::new().fallback(move |request: Request| {
                let answers = answers.clone();
                async move {
                    let uri = request.uri().clone();
                    respond(&answers, uri.path(), uri.query().unwrap_or(""))
                }
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
            ready.send(listener.local_addr().expect("addr").port()).expect("ready");
            axum::serve(listener, app).await.expect("serve");
        });
    });
    format!("http://127.0.0.1:{}", port.recv().expect("port"))
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

/// `nexus analytics coding-agents <extra>` over the span FROM to TO, or over the span in `extra`.
fn run(extra: &[&str], answers: Vec<Answer>) -> Run {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "nexus-analytics-coding-agents-web-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let url = gateway(answers);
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
    let mut argv: Vec<String> = ["analytics", "coding-agents"]
        .iter()
        .map(|arg| arg.to_string())
        .collect();
    argv.extend(extra.iter().map(|arg| arg.to_string()));
    if !extra.contains(&"--from") {
        argv.extend(["--from", FROM, "--to", TO].iter().map(|arg| arg.to_string()));
    }
    let code = run_cli(&argv, &ctx);
    Run {
        code,
        out: capture.0.out.borrow().join("\n"),
        err: capture.0.err.borrow().join("\n"),
    }
}

// What Gateway answers.

fn counts(started: u64, succeeded: u64, failed: u64, interrupted: u64, lost: u64) -> Value {
    json!({
        "started": started, "succeeded": succeeded, "failed": failed, "interrupted": interrupted, "lost": lost,
        "successRate": 0.5, "medianDurationMs": 600_000, "p90DurationMs": 600_000,
    })
}

fn keyed(key: &str, figures: Value) -> Value {
    let mut group = figures;
    group["key"] = json!(key);
    group
}

fn sessions(to: &str, group_by: &str, totals: Value, groups: Vec<Value>, series: Vec<Value>) -> Value {
    json!({
        "from": FROM, "to": to, "scope": "org", "approximate": true, "groupBy": group_by,
        "totals": totals, "groups": groups, "series": series,
    })
}

fn day(day: &str, figures: Value) -> Value {
    let mut figures = figures;
    figures["day"] = json!(day);
    figures
}

fn pull_requests() -> Value {
    let figures = json!({ "pullRequests": 41, "merged": 30, "measured": 35, "linesAdded": 1840, "linesRemoved": 310 });
    json!({
        "from": FROM, "to": TO, "groupBy": "agent", "totals": figures,
        "groups": [keyed("claude", figures.clone())], "series": [],
    })
}

fn own_plan(figures: Value) -> Value {
    let mut group = figures.clone();
    group["key"] = json!("claude");
    group["label"] = json!("claude");
    json!({
        "from": FROM, "to": TO, "groupBy": "agent", "scope": "org", "totals": figures,
        "groups": [group], "series": [],
    })
}

fn plan_figures() -> Value {
    json!({
        "calls": 120, "inputTokens": 5000, "outputTokens": 800, "cacheReadTokens": 100, "cacheCreationTokens": 0,
        "estimatedCostUsdDecimal": "1.25", "unpricedCalls": 0,
    })
}

fn adoption() -> Value {
    json!({ "from": FROM, "to": TO, "scope": "org", "days": [{
        "day": "2026-10-27", "engineers": 1, "products": [{ "product": "agents", "engineers": 1 }],
        "people": [{ "userId": "usr_ada", "email": "ada@example.com", "calls": 4 }], "subscription": [],
    }] })
}

/// Every route served: 16 sessions, no series, one pull request report and one own-plan report.
fn served() -> Vec<Answer> {
    let totals = counts(16, 5, 3, 1, 0);
    let one = |group_by: &str, key: &str| {
        sessions(
            TO,
            group_by,
            totals.clone(),
            vec![keyed(key, counts(4, 2, 1, 0, 0))],
            vec![],
        )
    };
    vec![
        ok(
            SESSIONS,
            Some("groupBy=day"),
            sessions(TO, "day", totals.clone(), vec![], vec![]),
        ),
        ok(SESSIONS, Some("groupBy=agent"), one("agent", "claude")),
        ok(SESSIONS, Some("groupBy=via"), one("via", "nexus")),
        ok(PULL_REQUESTS, Some("groupBy=agent"), pull_requests()),
        ok(SUBSCRIPTION, Some("groupBy=agent"), own_plan(plan_figures())),
        ok(ADOPTION, None, adoption()),
    ]
}

fn served_with_day(body: Value) -> Vec<Answer> {
    with(served(), ok(SESSIONS, Some("groupBy=day"), body))
}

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

/// The table whose header line holds every one of `words`: that line, then the rows up to the next blank line.
fn table_with<'a>(out: &'a str, words: &[&str]) -> Vec<&'a str> {
    let all: Vec<&str> = out.lines().collect();
    let start = all
        .iter()
        .position(|line| words.iter().all(|word| line.contains(word)))
        .unwrap_or_else(|| panic!("no table with {words:?}:\n{out}"));
    all[start..]
        .iter()
        .copied()
        .take_while(|line| !line.trim().is_empty())
        .collect()
}

/// The first line of `lines` that holds `name` as a word.
fn row_of<'a>(lines: &[&'a str], name: &str) -> &'a str {
    lines
        .iter()
        .copied()
        .find(|line| line.split_whitespace().any(|word| word == name))
        .unwrap_or_else(|| panic!("no row {name}:\n{}", lines.join("\n")))
}

/// The words of `row` after `name`.
fn cells_after<'a>(row: &'a str, name: &str) -> Vec<&'a str> {
    row.split_whitespace()
        .skip_while(|word| *word != name)
        .skip(1)
        .collect()
}

/// The tile that starts with `label`.
fn tile<'a>(out: &'a str, label: &str) -> &'a str {
    out.lines()
        .find(|line| line.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no tile {label}:\n{out}"))
}

fn has_tile(out: &str, label: &str) -> bool {
    out.lines().any(|line| line.trim_start().starts_with(label))
}

/// Today in UTC, as `YYYY-MM-DD`.
fn today() -> String {
    let day = time::OffsetDateTime::now_utc().date();
    format!("{:04}-{:02}-{:02}", day.year(), u8::from(day.month()), day.day())
}

// 1. Sessions per day

#[test]
fn the_sessions_per_day_are_a_table_newest_day_first_with_gaps_as_dashes_and_zeros_as_zeros() {
    let series = vec![
        day("2026-10-25", counts(4, 3, 0, 0, 0)),
        // A day with no session: real zeros.
        day("2026-10-26", counts(0, 0, 0, 0, 0)),
        // Gateway did not count the failed sessions of this day.
        day(
            "2026-10-27",
            json!({ "started": 5, "succeeded": 2, "failed": null, "interrupted": 1, "lost": 0 }),
        ),
    ];
    let body = sessions(TO, "day", counts(16, 5, 3, 1, 0), vec![], series);
    let table = run(&[], served_with_day(body));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let days = section(&table.out, "Sessions per day");
    for header in [
        "Day",
        "Sessions",
        "Succeeded",
        "Failed",
        "Interrupted",
        "Lost",
        "No outcome yet",
    ] {
        assert!(days[0].contains(header), "{header}: {days:?}");
    }
    let rows: Vec<&str> = days[1..].to_vec();
    assert_eq!(rows.len(), 3, "{days:?}");
    assert!(rows[0].contains("2026-10-27"), "{days:?}");
    assert!(rows[1].contains("2026-10-26"), "{days:?}");
    assert!(rows[2].contains("2026-10-25"), "{days:?}");
    // 4 started, 3 succeeded: one has no outcome yet.
    assert_eq!(cells_after(rows[2], "2026-10-25"), ["4", "3", "0", "0", "0", "1"]);
    // An empty day prints zeros, never dashes.
    assert_eq!(cells_after(rows[1], "2026-10-26"), ["0", "0", "0", "0", "0", "0"]);
    // The failed count and the sessions with no outcome yet cannot be told: a dash each, never a 0.
    assert_eq!(cells_after(rows[0], "2026-10-27"), ["5", "2", "–", "1", "0", "–"]);
}

#[test]
fn a_day_from_the_last_24_hours_is_marked_provisional() {
    let series = vec![
        day("2026-10-27", counts(2, 2, 0, 0, 0)),
        day(&today(), counts(3, 1, 0, 0, 0)),
    ];
    let body = sessions(&today(), "day", counts(5, 3, 0, 0, 0), vec![], series);
    let table = run(&["--from", "2026-10-27", "--to", &today()], served_with_day(body));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let days = section(&table.out, "Sessions per day");
    assert!(row_of(&days, &today()).contains("provisional"), "{days:?}");
    assert!(!row_of(&days, "2026-10-27").contains("provisional"), "{days:?}");
}

// 2. Outcomes out of started, in order

#[test]
fn outcomes_come_out_of_started_in_order_and_what_is_left_is_no_outcome_yet() {
    // One session started, and it is counted as succeeded and as lost (a lost session that ended later): 1, 0.
    let group = vec![
        keyed("claude", counts(1, 1, 0, 0, 1)),
        keyed("codex", counts(5, 1, 1, 0, 0)),
    ];
    let by_agent = sessions(TO, "agent", counts(6, 2, 1, 0, 0), group, vec![]);
    let day_with_excess = vec![day("2026-10-27", counts(1, 1, 0, 0, 1))];
    let by_day = sessions(TO, "day", counts(6, 2, 1, 0, 0), vec![], day_with_excess);
    let answers = with(
        with(served(), ok(SESSIONS, Some("groupBy=agent"), by_agent)),
        ok(SESSIONS, Some("groupBy=day"), by_day),
    );
    let table = run(&[], answers);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let agents = section(&table.out, "By agent");
    assert!(agents[0].contains("No outcome yet"), "{agents:?}");
    assert!(!table.out.contains("Running"), "{}", table.out);
    // Sessions, succeeded, failed, interrupted, lost, no outcome yet.
    assert_eq!(
        cells_after(row_of(&agents, "claude"), "claude")[..6],
        ["1", "1", "0", "0", "0", "0"]
    );
    assert_eq!(
        cells_after(row_of(&agents, "codex"), "codex")[..6],
        ["5", "1", "1", "0", "0", "3"]
    );
    let days = section(&table.out, "Sessions per day");
    assert_eq!(
        cells_after(row_of(&days, "2026-10-27"), "2026-10-27"),
        ["1", "1", "0", "0", "0", "0"]
    );
}

// 3. Success rate

#[test]
fn a_success_rate_never_reads_100_or_0_unless_it_is_exactly_that() {
    for (rate, shown) in [(0.9998, "99.9%"), (1.0, "100%"), (0.0004, "0.1%"), (0.0, "0%")] {
        let mut totals = counts(16, 5, 3, 1, 0);
        totals["successRate"] = json!(rate);
        let body = sessions(TO, "day", totals, vec![], vec![]);
        let table = run(&[], served_with_day(body));
        assert_eq!(table.code, 0, "{}{}", table.out, table.err);
        let line = tile(&table.out, "Success rate");
        assert!(line.split_whitespace().any(|word| word == shown), "{rate}: {line}");
        assert!(line.contains("of ended sessions, lost included"), "{rate}: {line}");
    }
}

#[test]
fn a_success_rate_of_a_span_that_ends_today_is_provisional_and_an_older_one_is_not() {
    let older = run(&[], served());
    assert_eq!(older.code, 0, "{}{}", older.out, older.err);
    assert!(
        !tile(&older.out, "Success rate").contains("provisional"),
        "{}",
        older.out
    );

    let body = sessions(&today(), "day", counts(16, 5, 3, 1, 0), vec![], vec![]);
    let current = run(&["--from", "2026-12-01", "--to", &today()], served_with_day(body));
    assert_eq!(current.code, 0, "{}{}", current.out, current.err);
    let line = tile(&current.out, "Success rate");
    assert!(line.split_whitespace().any(|word| word == "50%"), "{line}");
    assert!(line.contains("provisional"), "{line}");
}

#[test]
fn a_success_rate_gateway_sends_as_null_stays_out_and_a_server_zero_prints_zero() {
    let mut open = counts(3, 0, 0, 0, 0);
    open["successRate"] = Value::Null;
    let table = run(&[], served_with_day(sessions(TO, "day", open, vec![], vec![])));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(!has_tile(&table.out, "Success rate"), "{}", table.out);
    assert!(!table.out.contains("provisional"), "{}", table.out);

    let mut none_won = counts(3, 0, 3, 0, 0);
    none_won["successRate"] = json!(0);
    let table = run(&[], served_with_day(sessions(TO, "day", none_won, vec![], vec![])));
    let line = tile(&table.out, "Success rate");
    assert!(line.split_whitespace().any(|word| word == "0%"), "{line}");
}

// 4. Pull requests

#[test]
fn pull_request_merged_and_lines_say_how_many_have_github_figures() {
    let table = run(&[], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    for label in ["Merged", "Lines added", "Lines removed"] {
        assert!(
            tile(&table.out, label).contains("of 35 with GitHub figures"),
            "{label}: {}",
            table.out
        );
    }
    // The count of pull requests is not over the ones with GitHub figures.
    assert!(
        !table
            .out
            .lines()
            .any(|line| line.contains("41") && line.contains("with GitHub figures")),
        "{}",
        table.out
    );
    let requests = table_with(&table.out, &["Agent", "With GitHub figures"]);
    // Pull requests, with GitHub figures, merged, lines added, lines removed.
    assert_eq!(
        cells_after(row_of(&requests, "claude"), "claude"),
        ["41", "35", "30", "1,840", "310"]
    );
}

#[test]
fn a_measured_zero_in_the_pull_request_figures_prints_zero() {
    let figures = json!({ "pullRequests": 4, "merged": 0, "measured": 2, "linesAdded": 0, "linesRemoved": 12 });
    let report = json!({
        "from": FROM, "to": TO, "groupBy": "agent", "totals": figures,
        "groups": [keyed("claude", figures.clone())], "series": [],
    });
    let table = run(&[], with(served(), ok(PULL_REQUESTS, Some("groupBy=agent"), report)));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        tile(&table.out, "Merged").contains("0 of 2 with GitHub figures"),
        "{}",
        table.out
    );
    let added = tile(&table.out, "Lines added");
    assert!(
        added.contains('0') && added.contains("of 2 with GitHub figures"),
        "{added}"
    );
    let removed = tile(&table.out, "Lines removed");
    assert!(
        removed.contains("12") && removed.contains("of 2 with GitHub figures"),
        "{removed}"
    );
    let requests = table_with(&table.out, &["Agent", "With GitHub figures"]);
    assert_eq!(
        cells_after(row_of(&requests, "claude"), "claude"),
        ["4", "2", "0", "0", "12"]
    );
}

// 5. The own-plan estimate

#[test]
fn the_own_plan_estimate_keeps_its_decimal_digits_and_says_how_many_calls_it_leaves_out() {
    let mut figures = plan_figures();
    figures["estimatedCostUsdDecimal"] = json!("0.012345");
    figures["unpricedCalls"] = json!(3);
    let table = run(
        &[],
        with(served(), ok(SUBSCRIPTION, Some("groupBy=agent"), own_plan(figures))),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let line = tile(&table.out, "Estimated cost");
    assert!(line.contains("~$0.012345"), "{line}");
    assert!(line.contains("3 calls with no list price left out"), "{line}");
    let plan = table_with(&table.out, &["Agent", "Estimated cost"]);
    assert!(row_of(&plan, "claude").contains("~$0.012345"), "{plan:?}");

    // Whole cents keep two decimals, and with no call left out the tile says what the price is.
    let table = run(&[], served());
    let line = tile(&table.out, "Estimated cost");
    assert!(line.contains("~$1.25") && line.contains("at list price"), "{line}");
    assert!(!line.contains("left out"), "{line}");
}

#[test]
fn the_own_plan_input_tokens_need_the_input_figure_and_add_the_cache_to_it() {
    let table = run(&[], served());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    // 5,000 input and 100 cache reads.
    assert!(tile(&table.out, "Input tokens").contains("5,100"), "{}", table.out);

    // The cache's tokens alone are not the input: with no input figure there is none to print.
    let mut figures = plan_figures();
    figures["inputTokens"] = Value::Null;
    let table = run(
        &[],
        with(served(), ok(SUBSCRIPTION, Some("groupBy=agent"), own_plan(figures))),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(!table.out.contains("Input tokens"), "{}", table.out);
    assert!(has_tile(&table.out, "Output tokens"), "{}", table.out);
}

// 6. A Gateway that does not serve the sessions route

#[test]
fn without_the_sessions_route_the_pull_requests_and_the_own_plan_still_print() {
    let table = run(&[], without(served(), SESSIONS));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table
            .out
            .contains("This Gateway does not serve GET /v1/analytics/agents/sessions yet."),
        "{}",
        table.out
    );
    // The session tiles and the outcome sections need the sessions read.
    for label in [
        "Sessions",
        "Success rate",
        "Median duration",
        "By agent",
        "By access route",
    ] {
        assert!(!has_tile(&table.out, label), "{label}: {}", table.out);
    }
    // The people with an agent session, the pull requests and the own plan come from their own reads.
    assert!(has_tile(&table.out, "Active engineers"), "{}", table.out);
    assert!(
        table
            .out
            .lines()
            .any(|line| line.trim_start().starts_with("Pull requests") && line.contains("41")),
        "{}",
        table.out
    );
    assert!(
        tile(&table.out, "Merged").contains("30 of 35 with GitHub figures"),
        "{}",
        table.out
    );
    assert!(table.out.contains("reported, not metered"), "{}", table.out);
    assert!(tile(&table.out, "Estimated cost").contains("~$1.25"), "{}", table.out);
}

#[test]
fn without_the_sessions_route_json_prints_null_for_it_and_the_other_reads_as_sent() {
    let printed = run(&["--json"], without(served(), SESSIONS));
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert!(report["sessions"].is_null(), "{report}");
    assert!(report["byAgent"].is_null(), "{report}");
    assert_eq!(report["pullRequests"], pull_requests());
    assert_eq!(report["ownPlan"], own_plan(plan_figures()));
}
