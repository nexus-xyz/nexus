//! `nexus analytics cloud` and `nexus analytics artifacts` where they used to differ from the Usage tabs they mirror:
//! the per-day tables, the plan's hours note, a failed spend read and the role gate, the `--json` product guard, and
//! the Reports tile.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use nexus_cli::{Capture, Captured, Context, run_cli};
use serde_json::{Value, json};

const SPAN: [&str; 4] = ["--from", "2026-10-01", "--to", "2026-10-28"];

fn answer(status: u16, body: Value) -> Response {
    (StatusCode::from_u16(status).expect("status"), axum::Json(body)).into_response()
}

fn not_found() -> Response {
    answer(
        404,
        json!({ "error": { "message": "no such endpoint", "type": "not_found" } }),
    )
}

fn boom() -> Value {
    json!({ "error": { "message": "boom", "type": "internal_error" } })
}

fn forbidden() -> Value {
    json!({ "error": { "message": "owners and admins only", "type": "forbidden", "code": "role_required" } })
}

fn spend_group(key: &str, label: &str, spent: Value) -> Value {
    json!({ "key": key, "label": label, "spentUsd": spent, "calls": 3, "share": 0.5 })
}

/// The Overview's report by product, with `series` as its days.
fn spend_report(series: Value) -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "product", "scope": "org",
        "totals": { "spentUsd": 942.5, "calls": 6 },
        "groups": [spend_group("core", "Core", json!(900)), spend_group("cloud/compute", "Cloud", json!(42.5))],
        "series": series,
    })
}

/// The report held to cloud spend, by person or by team; it names the product it is held to.
fn cloud_spend_by(group_by: &str) -> Value {
    let groups = if group_by == "team" {
        vec![spend_group("team_web", "Web", json!(40))]
    } else {
        vec![spend_group("usr_ada", "ada@example.com", json!(30.5))]
    };
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": group_by, "scope": "org", "product": "cloud/compute",
        "totals": { "spentUsd": 30.5, "calls": 3 }, "groups": groups, "series": [],
    })
}

/// The cloud route by day, with `series` as its days and the plan's hours as given.
fn machines_by_day(series: Value, allowance: Value, status: Option<&str>) -> Value {
    let mut body = json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "day",
        "totals": { "sessionsStarted": 14, "machineHours": 36.5, "planHours": 20 },
        "groups": [], "series": series, "allowance": allowance,
    });
    if let Some(status) = status {
        body["allowanceStatus"] = json!(status);
    }
    body
}

fn included() -> Value {
    json!({ "resetAt": "2026-11-01T00:00:00Z", "includedHours": 100, "usedHours": 20, "leftHours": 80 })
}

fn machines_by_person() -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "person",
        "totals": { "sessionsStarted": 9, "machineHours": 25.5, "planHours": 14 },
        "groups": [{ "userId": "usr_ada", "sessionsStarted": 9, "machineHours": 25.5, "planHours": 14 }],
        "series": [], "allowance": null,
    })
}

fn artifacts_body(series: Value) -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28",
        "published": { "pages": 12, "chats": 5, "sessions": 3 },
        "byAudience": [{ "audience": "org", "count": 7 }],
        "topAuthors": [{ "userId": "usr_ada", "count": 9 }],
        "series": series,
        "external": { "opens": 31, "readers": 8, "requests": 2, "reports": 1 },
    })
}

/// A Gateway that serves every route these verbs read, with no days in its series.
fn healthy(path: &str, query: &str) -> Response {
    match path {
        "/v1/analytics/usage" if query.contains("product=cloud/compute") => answer(
            200,
            cloud_spend_by(if query.contains("groupBy=team") {
                "team"
            } else {
                "person"
            }),
        ),
        "/v1/analytics/usage" if query.contains("groupBy=product") => answer(200, spend_report(json!([]))),
        "/v1/analytics/cloud" if query.contains("groupBy=person") => answer(200, machines_by_person()),
        "/v1/analytics/cloud" if query.contains("groupBy=day") => {
            answer(200, machines_by_day(json!([]), included(), Some("included")))
        }
        "/v1/analytics/artifacts" => answer(200, artifacts_body(json!([]))),
        _ => not_found(),
    }
}

/// `healthy`, except that `path` with a query holding `needle` answers `status` and `body`.
fn but(
    path: &'static str,
    needle: &'static str,
    status: u16,
    body: Value,
) -> impl Fn(&str, &str) -> Response + Send + Sync + 'static {
    move |got, query| {
        if got == path && query.contains(needle) {
            answer(status, body.clone())
        } else {
            healthy(got, query)
        }
    }
}

/// `healthy`, except for the spend report and the cloud route by day.
fn serving(spend: Value, by_day: Value) -> impl Fn(&str, &str) -> Response + Send + Sync + 'static {
    move |path, query| match path {
        "/v1/analytics/usage" if query.contains("groupBy=product") => answer(200, spend.clone()),
        "/v1/analytics/cloud" if query.contains("groupBy=day") => answer(200, by_day.clone()),
        _ => healthy(path, query),
    }
}

type Route = Arc<dyn Fn(&str, &str) -> Response + Send + Sync>;

/// A stand-in Gateway on a free port.
fn gateway(route: Route) -> String {
    let (ready, port) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let app = Router::new().fallback(move |request: Request| {
                let route = route.clone();
                async move {
                    let uri = request.uri().clone();
                    route(uri.path(), &uri.query().unwrap_or("").replace("%2F", "/"))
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

fn run(argv: &[&str], route: impl Fn(&str, &str) -> Response + Send + Sync + 'static) -> Run {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "nexus-cloud-web-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let url = gateway(Arc::new(route));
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
        cwd: dir.clone(),
        interactive: false,
        exe_path: None,
        columns: None,
        picker: false,
    };
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let code = run_cli(&argv, &ctx);
    let _ = std::fs::remove_dir_all(&dir);
    Run {
        code,
        out: capture.0.out.borrow().join("\n"),
        err: capture.0.err.borrow().join("\n"),
    }
}

/// `argv` with the span flags after it.
fn over_span(argv: &[&'static str]) -> Vec<&'static str> {
    argv.iter().copied().chain(SPAN).collect()
}

/// The first line that holds `text`.
fn line<'a>(out: &'a str, text: &str) -> &'a str {
    out.lines()
        .find(|line| line.contains(text))
        .unwrap_or_else(|| panic!("no line with {text}:\n{out}"))
}

/// A table row without its mark (`·`, or `-` on a plain terminal).
fn unmarked(line: &str) -> &str {
    let line = line.trim_start();
    line.strip_prefix("· ")
        .or_else(|| line.strip_prefix("- "))
        .unwrap_or(line)
}

/// The index of the table row that starts with `day`. The head line starts with the tab's name, so it never matches.
fn day_at(out: &str, day: &str) -> Option<usize> {
    out.lines().position(|line| unmarked(line).starts_with(day))
}

/// The cells of the table row for `day`.
fn day_cells<'a>(out: &'a str, day: &str) -> Vec<&'a str> {
    let at = day_at(out, day).unwrap_or_else(|| panic!("no row for {day}:\n{out}"));
    unmarked(out.lines().nth(at).expect("row")).split_whitespace().collect()
}

// ---------------------------------------------------------------- cloud

#[test]
fn cloud_prints_a_table_by_day_newest_first_with_gaps_and_real_zeros() {
    let spend = spend_report(json!([
        { "day": "2026-10-01", "spentUsd": 3.5, "groups": { "core": 2.0, "cloud/compute": 1.25 },
          "groupsDecimal": { "core": "2.000000", "cloud/compute": "1.500000" } },
        { "day": "2026-10-02", "spentUsd": 3.0, "groups": { "core": 3.0 }, "groupsDecimal": { "core": "3.000000" } },
        { "day": "2026-10-03", "spentUsd": 0, "groups": { "cloud/compute": 0 },
          "groupsDecimal": { "cloud/compute": "0.000000" } },
    ]));
    let machines = machines_by_day(
        json!([
            { "day": "2026-10-01", "sessionsStarted": 3, "machineHours": 4.5, "planHours": 1 },
            { "day": "2026-10-02", "sessionsStarted": 0, "machineHours": 0, "planHours": 0 },
            { "day": "2026-10-03", "sessionsStarted": null, "machineHours": 2, "planHours": null },
            { "day": "2026-10-05", "sessionsStarted": 1, "machineHours": 1, "planHours": 0 },
        ]),
        included(),
        Some("included"),
    );
    let table = run(&over_span(&["analytics", "cloud"]), serving(spend, machines));
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("By day"), "{}", table.out);
    // The decimal string wins over the number, a real 0 prints as 0, and a figure a series lacks is a dash.
    assert_eq!(
        day_cells(&table.out, "2026-10-01"),
        ["2026-10-01", "$1.50", "3", "4.5", "h"]
    );
    assert_eq!(day_cells(&table.out, "2026-10-02"), ["2026-10-02", "–", "0", "0", "h"]);
    assert_eq!(
        day_cells(&table.out, "2026-10-03"),
        ["2026-10-03", "$0.00", "–", "2", "h"]
    );
    assert_eq!(day_cells(&table.out, "2026-10-05"), ["2026-10-05", "–", "1", "1", "h"]);
    // A day neither series names is not made up.
    assert_eq!(day_at(&table.out, "2026-10-04"), None, "{}", table.out);
    let order: Vec<usize> = ["2026-10-05", "2026-10-03", "2026-10-02", "2026-10-01"]
        .iter()
        .map(|day| day_at(&table.out, day).expect("row"))
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{}", table.out);
}

#[test]
fn cloud_with_no_series_prints_no_table_by_day() {
    let table = run(&over_span(&["analytics", "cloud"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(!table.out.contains("By day"), "{}", table.out);
    assert!(table.out.contains("By person"), "{}", table.out);
}

#[test]
fn the_hours_note_follows_the_allowance_status() {
    let note = |allowance: Value, status: Option<&str>| {
        let table = run(
            &over_span(&["analytics", "cloud"]),
            serving(spend_report(json!([])), machines_by_day(json!([]), allowance, status)),
        );
        assert_eq!(table.code, 0, "{}{}", table.out, table.err);
        line(&table.out, "Hours used").to_string()
    };
    let counted = note(included(), Some("included"));
    assert!(
        counted.contains("20 h of the plan's 100 h used this usage month, resets Nov 1"),
        "{counted}"
    );
    let unavailable = note(Value::Null, Some("unavailable"));
    assert!(
        unavailable.contains("the plan's cloud hours did not load"),
        "{unavailable}"
    );
    assert!(!unavailable.contains("includes no cloud hours"), "{unavailable}");
    let no_hours = note(Value::Null, Some("no_hours"));
    assert!(no_hours.contains("the plan includes no cloud hours"), "{no_hours}");
    // No allowance and no reason to give: the figure stands alone.
    for status in [Some("not_enabled"), None] {
        let bare = note(Value::Null, status);
        assert!(bare.contains("36.5 h") && !bare.contains("plan"), "{status:?}: {bare}");
    }
}

#[test]
fn a_failed_spend_read_says_did_not_load_and_keeps_the_cloud_figures() {
    let failing = || but("/v1/analytics/usage", "groupBy=product", 500, boom());
    let table = run(&over_span(&["analytics", "cloud"]), failing());
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        line(&table.out, "Cloud spend").contains("Did not load"),
        "{}",
        table.out
    );
    assert!(table.out.contains("boom"), "{}", table.out);
    assert!(line(&table.out, "Sessions started").contains("14"), "{}", table.out);
    assert!(line(&table.out, "Hours used").contains("36.5"), "{}", table.out);
    assert!(table.out.contains("ada@example.com"), "{}", table.out);
    // The head still names the span.
    assert!(line(&table.out, "Cloud").contains("2026-10-28"), "{}", table.out);

    let printed = run(&over_span(&["analytics", "cloud", "--json"]), failing());
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report["spend"]["error"]["status"], 500);
    assert_eq!(report["machines"]["totals"]["sessionsStarted"], 14);
}

#[test]
fn a_403_from_a_cloud_read_fails_the_verb_and_prints_no_spend() {
    // A member's own usage answers the spend read, so it must never print as the organization's Cloud row.
    for (path, needle) in [
        ("/v1/analytics/cloud", "groupBy=day"),
        ("/v1/analytics/cloud", "groupBy=person"),
        ("/v1/analytics/usage", "groupBy=product"),
        ("/v1/analytics/usage", "groupBy=team"),
    ] {
        for json_flag in [false, true] {
            let mut argv = over_span(&["analytics", "cloud"]);
            if json_flag {
                argv.push("--json");
            }
            let table = run(&argv, but(path, needle, 403, forbidden()));
            assert_ne!(table.code, 0, "{path} {needle}: {}{}", table.out, table.err);
            assert!(
                table.err.contains("owners and admins only"),
                "{path} {needle}: {}",
                table.err
            );
            assert!(table.out.trim().is_empty(), "{path} {needle}: {}", table.out);
        }
    }
}

#[test]
fn spend_and_machines_both_failing_fails_the_verb() {
    let table = run(&over_span(&["analytics", "cloud"]), |path, query| {
        let spend = path == "/v1/analytics/usage" && query.contains("groupBy=product");
        let machines = path == "/v1/analytics/cloud" && query.contains("groupBy=day");
        if spend || machines {
            answer(500, boom())
        } else {
            healthy(path, query)
        }
    });
    assert_ne!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.err.contains("boom"), "{}", table.err);
    assert!(!table.out.contains("Cloud spend"), "{}", table.out);
}

#[test]
fn cloud_json_holds_spend_by_person_and_team_to_the_cloud_product() {
    // A Gateway that ignores `product` answers every product's spend, with no `product` field, or another one.
    let ignored = json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "person", "scope": "org",
        "totals": { "spentUsd": 777.5, "calls": 9 },
        "groups": [spend_group("usr_zed", "zed@example.com", json!(777.5))], "series": [],
    });
    let mut other_product = ignored.clone();
    other_product["product"] = json!("core");
    for body in [ignored, other_product] {
        let printed = run(
            &over_span(&["analytics", "cloud", "--json"]),
            but("/v1/analytics/usage", "product=cloud/compute", 200, body),
        );
        assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
        assert!(!printed.out.contains("zed"), "{}", printed.out);
        let report: Value = serde_json::from_str(&printed.out).expect("json");
        assert_eq!(report["spendByPerson"], Value::Null);
        assert_eq!(report["spendByTeam"], Value::Null);
        // The reads that do name cloud spend, and the machines, are untouched.
        assert_eq!(report["spend"], spend_report(json!([])));
        assert_eq!(report["machinesByPerson"], machines_by_person());
    }
    // A body that names the product stays as sent, and a failed read stays an error.
    let printed = run(
        &over_span(&["analytics", "cloud", "--json"]),
        but("/v1/analytics/usage", "groupBy=team", 500, boom()),
    );
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report["spendByPerson"], cloud_spend_by("person"));
    assert_eq!(report["spendByTeam"]["error"]["status"], 500);
}

// ---------------------------------------------------------------- artifacts

#[test]
fn artifacts_prints_shares_per_day_newest_first_with_real_zeros_and_no_made_up_days() {
    let series = json!([
        { "day": "2026-10-01", "published": 2 },
        { "day": "2026-10-02", "published": 0 },
        { "day": "2026-10-03", "published": null },
        { "day": "2026-10-04", "published": 5 },
    ]);
    let table = run(
        &over_span(&["analytics", "artifacts"]),
        but("/v1/analytics/artifacts", "", 200, artifacts_body(series)),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("Shares per day"), "{}", table.out);
    assert_eq!(day_cells(&table.out, "2026-10-04"), ["2026-10-04", "5"]);
    assert_eq!(day_cells(&table.out, "2026-10-02"), ["2026-10-02", "0"]);
    assert_eq!(day_cells(&table.out, "2026-10-01"), ["2026-10-01", "2"]);
    // A day with no count and a day the answer lacks have no row: never a 0.
    assert_eq!(day_at(&table.out, "2026-10-03"), None, "{}", table.out);
    assert_eq!(day_at(&table.out, "2026-10-05"), None, "{}", table.out);
    let order: Vec<usize> = ["2026-10-04", "2026-10-02", "2026-10-01"]
        .iter()
        .map(|day| day_at(&table.out, day).expect("row"))
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{}", table.out);

    let empty = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(empty.code, 0, "{}{}", empty.out, empty.err);
    assert!(!empty.out.contains("Shares per day"), "{}", empty.out);
}

#[test]
fn the_reports_figure_says_it_counts_since_each_share_was_made() {
    let table = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let reports = line(&table.out, "Reports");
    assert!(reports.contains('1'), "{reports}");
    assert!(
        reports.contains("of public links, since each share was made"),
        "{reports}"
    );
    assert!(line(&table.out, "Opens outside").contains("all time"), "{}", table.out);

    // No figure, no tile, and no description left over.
    let mut body = artifacts_body(json!([]));
    body["external"]["reports"] = Value::Null;
    let bare = run(
        &over_span(&["analytics", "artifacts"]),
        but("/v1/analytics/artifacts", "", 200, body),
    );
    assert!(!bare.out.contains("Reports"), "{}", bare.out);
    assert!(!bare.out.contains("since each share was made"), "{}", bare.out);
}
