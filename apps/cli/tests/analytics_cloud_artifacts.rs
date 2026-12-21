//! `nexus analytics cloud` and `nexus analytics artifacts` against a stand-in Gateway: the routes each verb reads, what
//! its tiles and tables print, and how a route Gateway does not serve or one that fails shows.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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

/// `spent` is a JSON number: a whole one is an integer, as `--json` prints it (it prints 900.0 as 900).
fn spend_group(key: &str, label: &str, spent: Value) -> Value {
    json!({
        "key": key, "label": label, "spentUsd": spent, "calls": 3, "inputTokens": 300, "outputTokens": 30,
        "share": 0.5,
    })
}

/// The Overview's report by product: Core is the big row, Cloud (`cloud/compute`) the one the tab reads.
fn spend_by_product() -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "product", "scope": "org",
        "totals": { "spentUsd": 942.5, "calls": 6, "inputTokens": 600, "outputTokens": 60 },
        "groups": [spend_group("core", "Core", json!(900)), spend_group("cloud/compute", "Cloud", json!(42.5))],
        "series": [],
    })
}

/// The report held to cloud spend, by person or by team; it names the product it is held to.
fn cloud_spend_by(group_by: &str) -> Value {
    let groups = if group_by == "team" {
        vec![
            spend_group("team_web", "Web", json!(40)),
            spend_group("unassigned", "No team", json!(2.5)),
        ]
    } else {
        vec![
            spend_group("usr_ada", "ada@example.com", json!(30.5)),
            spend_group("usr_bo", "bo@example.com", json!(12)),
        ]
    };
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": group_by, "scope": "org", "product": "cloud/compute",
        "totals": { "spentUsd": 42.5, "calls": 6, "inputTokens": 600, "outputTokens": 60 },
        "groups": groups, "series": [],
    })
}

fn machines_by_day() -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "day",
        "totals": { "sessionsStarted": 14, "machineHours": 36.5, "planHours": 20 },
        "groups": [], "series": [],
        "allowance": { "resetAt": "2026-11-01T00:00:00Z", "includedHours": 100, "usedHours": 20, "leftHours": 80 },
    })
}

fn machines_by_person() -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "person",
        "totals": { "sessionsStarted": 14, "machineHours": 36.5, "planHours": 20 },
        "groups": [
            { "userId": "usr_ada", "sessionsStarted": 9, "machineHours": 25.5, "planHours": 14 },
            { "userId": "usr_bo", "sessionsStarted": 5, "machineHours": 11, "planHours": 6 },
        ],
        "series": [], "allowance": null,
    })
}

/// A body whose figures Gateway did not measure.
fn machines_unmeasured() -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "day",
        "totals": { "sessionsStarted": null, "machineHours": null, "planHours": null },
        "groups": [], "series": [], "allowance": null,
    })
}

fn artifacts_body() -> Value {
    json!({
        "from": "2026-10-01", "to": "2026-10-28",
        "published": { "pages": 12, "chats": 5, "sessions": 3 },
        "byAudience": [
            { "audience": "org", "count": 7 },
            { "audience": "teams", "count": 4 },
            { "audience": "people", "count": 2 },
            { "audience": "external", "count": 1 },
        ],
        "topAuthors": [{ "userId": "usr_ada", "count": 9 }, { "userId": "usr_bo", "count": 4 }],
        "series": [],
        "external": { "opens": 31, "readers": 8, "requests": 2, "reports": 1 },
    })
}

/// A Gateway that serves every route these verbs read.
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
        "/v1/analytics/usage" if query.contains("groupBy=product") => answer(200, spend_by_product()),
        "/v1/analytics/cloud" if query.contains("groupBy=person") => answer(200, machines_by_person()),
        "/v1/analytics/cloud" if query.contains("groupBy=day") => answer(200, machines_by_day()),
        "/v1/analytics/artifacts" => answer(200, artifacts_body()),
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

type Route = Arc<dyn Fn(&str, &str) -> Response + Send + Sync>;

/// A stand-in Gateway. It logs each path and query, with `%2F` read back as `/`.
fn gateway(route: Route) -> (String, Arc<Mutex<Vec<String>>>) {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let (ready, port) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let app = Router::new().fallback(move |request: Request| {
                let log = log.clone();
                let route = route.clone();
                async move {
                    let uri = request.uri().clone();
                    let target = uri
                        .path_and_query()
                        .map(|p| p.to_string())
                        .unwrap_or_default()
                        .replace("%2F", "/");
                    log.lock().expect("log").push(target);
                    route(uri.path(), &uri.query().unwrap_or("").replace("%2F", "/"))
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

fn run(argv: &[&str], route: impl Fn(&str, &str) -> Response + Send + Sync + 'static) -> Run {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "nexus-cloud-artifacts-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let (url, seen) = gateway(Arc::new(route));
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
    let seen = seen.lock().expect("seen").clone();
    let _ = std::fs::remove_dir_all(&dir);
    Run {
        code,
        out: capture.0.out.borrow().join("\n"),
        err: capture.0.err.borrow().join("\n"),
        seen,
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

/// The row of a table that starts with `label`, whatever its case.
fn row<'a>(out: &'a str, label: &str) -> &'a str {
    out.lines()
        .find(|line| {
            line.trim_start()
                .trim_start_matches("· ")
                .to_lowercase()
                .starts_with(label)
        })
        .unwrap_or_else(|| panic!("no row for {label}:\n{out}"))
}

fn asked(run: &Run, path: &str) -> bool {
    run.seen.iter().any(|seen| seen == path)
}

/// A request for the usage report held to cloud spend, by `group_by`, with its span first.
fn asked_for_cloud_spend(run: &Run, span: &str, group_by: &str) -> bool {
    run.seen.iter().any(|seen| {
        seen.starts_with(&format!("/v1/analytics/usage?{span}"))
            && seen.contains("product=cloud/compute")
            && seen.contains(&format!("groupBy={group_by}"))
    })
}

fn has_no_span(path: &str) -> bool {
    !(path.contains("from=") || path.contains("?to=") || path.contains("&to="))
}

// ---------------------------------------------------------------- cloud

#[test]
fn cloud_reads_each_route_over_the_span_and_starts_with_the_spend() {
    let table = run(&over_span(&["analytics", "cloud"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let span = "from=2026-10-01&to=2026-10-28";
    assert_eq!(
        table.seen.first().map(String::as_str),
        Some("/v1/analytics/usage?from=2026-10-01&to=2026-10-28&groupBy=product"),
        "{:?}",
        table.seen
    );
    for path in [
        "/v1/analytics/cloud?from=2026-10-01&to=2026-10-28&groupBy=day",
        "/v1/analytics/cloud?from=2026-10-01&to=2026-10-28&groupBy=person",
    ] {
        assert!(asked(&table, path), "{path} not in {:?}", table.seen);
    }
    assert!(asked_for_cloud_spend(&table, span, "person"), "{:?}", table.seen);
    assert!(asked_for_cloud_spend(&table, span, "team"), "{:?}", table.seen);
    assert_eq!(table.seen.len(), 5, "{:?}", table.seen);
}

#[test]
fn cloud_with_no_span_flags_sends_no_from_or_to() {
    let table = run(&["analytics", "cloud"], healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    for path in [
        "/v1/analytics/usage?groupBy=product",
        "/v1/analytics/cloud?groupBy=day",
        "/v1/analytics/cloud?groupBy=person",
    ] {
        assert!(asked(&table, path), "{path} not in {:?}", table.seen);
    }
    assert!(asked_for_cloud_spend(&table, "", "person"), "{:?}", table.seen);
    assert!(asked_for_cloud_spend(&table, "", "team"), "{:?}", table.seen);
    assert!(table.seen.iter().all(|path| has_no_span(path)), "{:?}", table.seen);
}

#[test]
fn the_cloud_spend_tile_shows_the_cloud_compute_groups_dollars() {
    let table = run(&over_span(&["analytics", "cloud"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    let spend = line(&table.out, "Cloud spend");
    assert!(spend.contains("$42.50"), "{spend}");
    assert!(!spend.contains("900"), "Core's spend is not cloud spend: {spend}");
    assert!(line(&table.out, "Sessions started").contains("14"), "{}", table.out);
    assert!(line(&table.out, "Hours used").contains("36.5"), "{}", table.out);
}

#[test]
fn cloud_prints_spend_by_person_and_by_team() {
    let table = run(&over_span(&["analytics", "cloud"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("By person"), "{}", table.out);
    assert!(table.out.contains("By team"), "{}", table.out);
    assert!(table.out.contains("$30.50"), "{}", table.out);
    assert!(
        table.out.contains("usr_ada") || table.out.contains("ada@example.com"),
        "{}",
        table.out
    );
    assert!(table.out.contains("$40.00"), "{}", table.out);
    assert!(table.out.contains("Web"), "{}", table.out);
}

#[test]
fn a_null_cloud_figure_stays_out_and_is_never_zero() {
    let table = run(
        &over_span(&["analytics", "cloud"]),
        but("/v1/analytics/cloud", "groupBy=day", 200, machines_unmeasured()),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    for label in ["Sessions started", "Hours used"] {
        let tile = table.out.lines().find(|line| line.trim_start().starts_with(label));
        assert!(tile.is_none(), "{}", table.out);
    }
    assert!(!table.out.contains("Not measured"), "{}", table.out);
}

#[test]
fn a_cloud_route_gateway_does_not_serve_says_so() {
    let table = run(
        &over_span(&["analytics", "cloud"]),
        but("/v1/analytics/cloud", "", 404, json!({})),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table
            .out
            .contains("This Gateway does not serve GET /v1/analytics/cloud yet."),
        "{}",
        table.out
    );
    let hours = table
        .out
        .lines()
        .find(|line| line.trim_start().starts_with("Hours used"));
    assert!(hours.is_none(), "{}", table.out);
    assert!(!table.out.contains("Not measured"), "{}", table.out);
    assert!(!table.out.contains("Did not load"), "{}", table.out);
    // The spend does not come from that route: it stands.
    assert!(line(&table.out, "Cloud spend").contains("$42.50"), "{}", table.out);
}

#[test]
fn a_failed_secondary_cloud_read_prints_did_not_load_and_the_rest_stands() {
    let table = run(
        &over_span(&["analytics", "cloud"]),
        but(
            "/v1/analytics/cloud",
            "groupBy=person",
            500,
            json!({
                "error": { "message": "boom", "type": "internal_error" },
            }),
        ),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("Did not load"), "{}", table.out);
    assert!(line(&table.out, "Cloud spend").contains("$42.50"), "{}", table.out);
    assert!(line(&table.out, "Sessions started").contains("14"), "{}", table.out);
}

#[test]
fn a_failed_first_cloud_read_fails_the_verb() {
    let table = run(
        &over_span(&["analytics", "cloud"]),
        but(
            "/v1/analytics/usage",
            "groupBy=product",
            500,
            json!({
                "error": { "message": "boom", "type": "internal_error" },
            }),
        ),
    );
    assert_ne!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.err.contains("boom"), "{}", table.err);
    assert!(!table.out.contains("Cloud spend"), "{}", table.out);
}

#[test]
fn a_spend_body_that_does_not_name_cloud_compute_is_not_cloud_spend() {
    // A Gateway that ignores `product` answers every product's spend, with no `product` field, or another one.
    let ignored = json!({
        "from": "2026-10-01", "to": "2026-10-28", "groupBy": "person", "scope": "org",
        "totals": { "spentUsd": 777.5, "calls": 9 },
        "groups": [spend_group("usr_zed", "zed@example.com", json!(777.5))], "series": [],
    });
    let mut other_product = ignored.clone();
    other_product["product"] = json!("core");
    for body in [ignored, other_product] {
        let table = run(
            &over_span(&["analytics", "cloud"]),
            but("/v1/analytics/usage", "product=cloud/compute", 200, body),
        );
        assert_eq!(table.code, 0, "{}{}", table.out, table.err);
        assert!(!table.out.contains("777"), "{}", table.out);
        assert!(!table.out.contains("zed"), "{}", table.out);
        assert!(
            table.out.contains("This Gateway does not filter spend by product yet."),
            "{}",
            table.out
        );
        // The reads that do name cloud spend are untouched.
        assert!(line(&table.out, "Cloud spend").contains("$42.50"), "{}", table.out);
    }
}

#[test]
fn cloud_json_prints_one_object_keyed_by_read_name() {
    let printed = run(&over_span(&["analytics", "cloud", "--json"]), healthy);
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report["spend"], spend_by_product());
    assert_eq!(report["machines"], machines_by_day());
    assert_eq!(report["machinesByPerson"], machines_by_person());
    assert_eq!(report["spendByPerson"], cloud_spend_by("person"));
    assert_eq!(report["spendByTeam"], cloud_spend_by("team"));
}

#[test]
fn cloud_json_has_null_for_an_unserved_route() {
    let printed = run(
        &over_span(&["analytics", "cloud", "--json"]),
        but("/v1/analytics/cloud", "groupBy=person", 404, json!({})),
    );
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report["machinesByPerson"], Value::Null);
    assert_eq!(report["machines"], machines_by_day());
    assert_eq!(report["spend"], spend_by_product());
}

// ---------------------------------------------------------------- artifacts

#[test]
fn artifacts_reads_one_route_over_the_span_with_the_top_ten() {
    let table = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        asked(&table, "/v1/analytics/artifacts?from=2026-10-01&to=2026-10-28&top=10"),
        "{:?}",
        table.seen
    );
    assert_eq!(table.seen.len(), 1, "{:?}", table.seen);
}

#[test]
fn artifacts_with_no_span_flags_sends_no_from_or_to() {
    let table = run(&["analytics", "artifacts"], healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(asked(&table, "/v1/analytics/artifacts?top=10"), "{:?}", table.seen);
    assert!(table.seen.iter().all(|path| has_no_span(path)), "{:?}", table.seen);
}

#[test]
fn the_artifacts_tiles_count_what_was_published_and_opened_outside() {
    let table = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(line(&table.out, "Pages published").contains("12"), "{}", table.out);
    assert!(line(&table.out, "Chats shared").contains('5'), "{}", table.out);
    assert!(line(&table.out, "Sessions shared").contains('3'), "{}", table.out);
    assert!(line(&table.out, "Opens outside").contains("31"), "{}", table.out);
}

#[test]
fn by_audience_lists_each_audience_and_leaves_out_one_gateway_did_not_send() {
    let table = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("By audience"), "{}", table.out);
    // The web's names for the audiences: org, teams, people, external and public.
    assert!(row(&table.out, "organization").contains('7'), "{}", table.out);
    assert!(row(&table.out, "teams").contains('4'), "{}", table.out);
    assert!(row(&table.out, "people ").contains('2'), "{}", table.out);
    assert!(row(&table.out, "people outside").contains('1'), "{}", table.out);
    // Gateway sent no public row: no row, never a 0.
    assert!(!table.out.contains("Public link"), "{}", table.out);
    assert!(!table.out.contains("Not measured"), "{}", table.out);
}

#[test]
fn top_authors_come_by_rank() {
    let table = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("Top authors"), "{}", table.out);
    let ada = table.out.find("usr_ada").expect("first author");
    let bo = table.out.find("usr_bo").expect("second author");
    assert!(ada < bo, "{}", table.out);
    // Ranks only, as the web: an author's count stays out.
    assert!(line(&table.out, "usr_ada").contains('1'), "{}", table.out);
    assert!(line(&table.out, "usr_bo").contains('2'), "{}", table.out);
    assert!(!line(&table.out, "usr_ada").contains('9'), "{}", table.out);
}

#[test]
fn outside_the_organization_counts_readers_requests_and_reports() {
    let table = run(&over_span(&["analytics", "artifacts"]), healthy);
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.out.contains("Outside the organization"), "{}", table.out);
    assert!(line(&table.out, "Readers outside").contains('8'), "{}", table.out);
    assert!(line(&table.out, "Access requests").contains('2'), "{}", table.out);
    assert!(line(&table.out, "Reports").contains('1'), "{}", table.out);
}

#[test]
fn a_null_artifacts_figure_stays_out_and_is_never_zero() {
    let mut body = artifacts_body();
    body["published"]["pages"] = Value::Null;
    body["external"]["readers"] = Value::Null;
    let table = run(
        &over_span(&["analytics", "artifacts"]),
        but("/v1/analytics/artifacts", "", 200, body),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    for label in ["Pages published", "Readers outside"] {
        assert!(!table.out.contains(label), "{}", table.out);
    }
    assert!(!table.out.contains("Not measured"), "{}", table.out);
    // The figures Gateway did send still print.
    assert!(line(&table.out, "Chats shared").contains('5'), "{}", table.out);
}

#[test]
fn an_artifacts_route_gateway_does_not_serve_says_so() {
    let table = run(
        &over_span(&["analytics", "artifacts"]),
        but("/v1/analytics/artifacts", "", 404, json!({})),
    );
    assert_eq!(table.code, 0, "{}{}", table.out, table.err);
    assert!(
        table
            .out
            .contains("This Gateway does not serve GET /v1/analytics/artifacts yet."),
        "{}",
        table.out
    );
    assert!(!table.out.contains("Not measured"), "{}", table.out);
    assert!(!table.out.contains("Did not load"), "{}", table.out);
}

#[test]
fn a_failed_artifacts_read_fails_the_verb() {
    let table = run(
        &over_span(&["analytics", "artifacts"]),
        but(
            "/v1/analytics/artifacts",
            "",
            500,
            json!({
                "error": { "message": "boom", "type": "internal_error" },
            }),
        ),
    );
    assert_ne!(table.code, 0, "{}{}", table.out, table.err);
    assert!(table.err.contains("boom"), "{}", table.err);
}

#[test]
fn artifacts_json_prints_the_read_under_its_name() {
    let printed = run(&over_span(&["analytics", "artifacts", "--json"]), healthy);
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report, json!({ "artifacts": artifacts_body() }));
}

#[test]
fn artifacts_json_has_null_for_an_unserved_route() {
    let printed = run(
        &over_span(&["analytics", "artifacts", "--json"]),
        but("/v1/analytics/artifacts", "", 404, json!({})),
    );
    assert_eq!(printed.code, 0, "{}{}", printed.out, printed.err);
    let report: Value = serde_json::from_str(&printed.out).expect("json");
    assert_eq!(report, json!({ "artifacts": null }));
}
