use std::cell::RefCell;

use futures::{executor::block_on, stream::Iter};
use serde_json::{Value, json};

use super::*;
use crate::account::TENANT;
use crate::error::{Error, Result as CoreResult};
use crate::http::{Bytes, Exchange, Http, Method, Streamed};

type Headers = [(String, String)];
const PATH: &str = "/v1/analytics/usage?groupBy=day&from=2026-12-01&to=2026-12-22";

struct Fake(u16, Value, Value, RefCell<Vec<String>>);

impl Http for Fake {
    type Body = Iter<std::vec::IntoIter<CoreResult<Bytes>>>;
    async fn exchange(&self, method: Method, path: &str, _: &Headers, _: Option<Bytes>) -> CoreResult<Exchange> {
        self.3.borrow_mut().push(format!("{method} {path}"));
        let body = if path == TENANT { &self.1 } else { &self.2 };
        Ok(Exchange {
            status: if body.get("error").is_some() { self.0 } else { 200 },
            headers: vec![],
            body: Bytes::from(body.to_string()),
        })
    }
    async fn stream(&self, _: Method, _: &str, _: &Headers, _: Option<Bytes>) -> CoreResult<Streamed<Self::Body>> {
        unreachable!("usage reads do not stream")
    }
}

fn tenant(id: &str, slug: Option<&str>, permissions: &[&str]) -> Value {
    let mut body = json!({"tenant": {"id": id, "name": "Synthetic Org"}, "role": "member", "permissions": permissions});
    if let Some(slug) = slug {
        body["tenant"]["slug"] = json!(slug);
    }
    body
}

fn allowed() -> Value {
    tenant("ten_1", Some("acme"), &[READ_ALL])
}

fn usage() -> Value {
    json!({
        "from": "2026-12-01", "to": "2026-12-22", "groupBy": "day", "scope": "org",
        "totals": {"spentUsd": 12.5, "spentUsdDecimal": "12.345678", "calls": 11,
            "overspendPrevented": {"calls": 2, "amountUsd": 1.5, "amountUsdDecimal": "1.500000", "byLevel": {}}}
    })
}

fn read(tenant: Value, usage: Value, org: &str, today: &str) -> (std::result::Result<Month, Failure>, Fake) {
    let fake = Fake(200, tenant, usage, RefCell::default());
    let result = block_on(month(&fake, org, today));
    (result, fake)
}

fn denied(tenant: Value, org: &str) {
    let (result, fake) = read(tenant, usage(), org, "2026-12-22");
    assert_eq!(result, Err(Failure::Denied));
    assert_eq!(fake.3.borrow().clone(), vec![format!("GET {TENANT}")]);
}

#[test]
fn reads_totals_after_the_tenant_check() {
    for (tenant, org) in [
        (allowed(), "acme"),
        (tenant("ten_1", None, &[READ_ALL]), "ten_1"),
        (tenant("ten_1", Some(""), &[READ_ALL]), "ten_1"),
    ] {
        let (result, fake) = read(tenant, usage(), org, "2026-12-22");
        let month = result.expect("a month");
        assert_eq!((month.from.as_str(), month.to.as_str()), ("2026-12-01", "2026-12-22"));
        let t = month.totals;
        assert_eq!((t.spent_usd_decimal.as_deref(), t.calls), (Some("12.345678"), Some(11)));
        let p = month.overspend_prevented.expect("stopped");
        assert_eq!((p.calls, p.amount_usd_decimal.as_deref()), (Some(2), Some("1.500000")));
        let expected = vec![format!("GET {TENANT}"), format!("GET {PATH}")];
        assert_eq!(fake.3.borrow().clone(), expected);
    }
}

#[test]
fn denies_before_usage_and_reports_tenant_failure() {
    for id in ["", "   "] {
        denied(tenant(id, Some("acme"), &[READ_ALL]), "acme");
    }
    denied(tenant("ten_1", Some(""), &[READ_ALL]), "");
    denied(tenant("ten_1", Some("acme "), &[READ_ALL]), "acme");
    denied(tenant("ten_1", Some(" "), &[READ_ALL]), "ten_1");
    denied(tenant(" ten_1", None, &[READ_ALL]), "ten_1");
    denied(json!({"tenant": {"slug": "acme"}, "permissions": [READ_ALL]}), "acme");
    denied(json!({"tenant": {"id": "ten_1", "slug": "acme"}}), "acme");
    denied(
        json!({"tenant": {"id": "ten_1"}, "permissions": [READ_ALL, 1]}),
        "ten_1",
    );
    denied(
        json!({"tenant": {"id": "ten_1", "slug": false}, "permissions": [READ_ALL]}),
        "ten_1",
    );
    for org in ["Acme", "acme ", "ten_1", "Synthetic Org"] {
        denied(allowed(), org);
    }
    denied(tenant("ten_1", None, &[READ_ALL]), "acme");
    for permissions in [vec![], vec!["spend.read_own"], vec!["spend.read_all "]] {
        denied(tenant("ten_1", Some("acme"), &permissions), "acme");
    }
    denied(
        json!({"tenant": {"id": "ten_1", "slug": "acme"}, "role": "owner", "permissions": []}),
        "acme",
    );
    let fake = Fake(401, json!({"error": {}}), usage(), RefCell::default());
    let result = block_on(month(&fake, "acme", "2026-12-22"));
    assert!(matches!(result, Err(Failure::Gateway(Error::Core(error))) if error.status == 401));
    assert_eq!(*fake.3.borrow(), [format!("GET {TENANT}")]);
}

#[test]
fn only_named_tenant_fields_can_authorize_a_read() {
    for account in [
        json!([{"id": "ten_1", "slug": "acme"}, [READ_ALL]]),
        json!({"tenant": ["ten_1", "acme"], "permissions": [READ_ALL]}),
        json!({"tenant": {"id": null, "slug": "acme"}, "permissions": [READ_ALL]}),
        json!({"tenant": {"id": "ten_1", "slug": "acme"}, "permissions": READ_ALL}),
    ] {
        denied(account, "acme");
    }
}

#[test]
fn a_null_slug_does_not_authorize_by_id() {
    denied(
        json!({"tenant": {"id": "ten_1", "slug": null}, "permissions": [READ_ALL]}),
        "ten_1",
    );
}

#[test]
fn reports_usage_failure_after_the_tenant_check() {
    let fake = Fake(503, allowed(), json!({"error": {}}), RefCell::default());
    let result = block_on(month(&fake, "acme", "2026-12-22"));
    assert!(matches!(result, Err(Failure::Gateway(Error::Core(error))) if error.status == 503));
    assert_eq!(*fake.3.borrow(), [format!("GET {TENANT}"), format!("GET {PATH}")]);
}

#[test]
fn keeps_exact_decimal_zero_and_missing_totals() {
    let mut missing = usage();
    missing["totals"] = json!({"spentUsd": 12.5, "calls": null});
    let month = read(allowed(), missing, "acme", "2026-12-22").0.expect("a month");
    assert_eq!((month.totals.spent_usd_decimal, month.totals.calls), (None, None));
    assert_eq!(month.overspend_prevented, None);
    let mut zero = usage();
    zero["totals"] = json!({
        "spentUsd": 99.9, "spentUsdDecimal": "0.000000", "calls": 0,
        "overspendPrevented": {"calls": 0, "amountUsd": 99.9, "amountUsdDecimal": "0.000000"}
    });
    let month = read(allowed(), zero, "acme", "2026-12-22").0.expect("a month");
    let t = month.totals;
    assert_eq!((t.spent_usd_decimal.as_deref(), t.calls), (Some("0.000000"), Some(0)));
    let p = month.overspend_prevented.expect("stopped");
    assert_eq!((p.calls, p.amount_usd_decimal.as_deref()), (Some(0), Some("0.000000")));
}

#[test]
fn invalid_calendar_dates_never_reach_analytics() {
    for date in [
        "",
        "2026-02-29",
        "1900-02-29",
        "2026-11-31",
        "2026-12-22&person=me",
        "2026-00-01",
        "2026-01-0/",
    ] {
        let (result, fake) = read(allowed(), usage(), "acme", date);
        assert_eq!(result, Err(Failure::InvalidResponse), "{date}");
        assert!(fake.3.borrow().is_empty());
    }
}

#[test]
fn uses_caller_supplied_utc_month_boundaries() {
    for (today, from) in [
        ("2024-02-29", "2024-02-01"),
        ("2000-02-29", "2000-02-01"),
        ("2026-12-31", "2026-12-01"),
        ("2027-01-01", "2027-01-01"),
    ] {
        let mut usage = usage();
        usage["from"] = json!(from);
        usage["to"] = json!(today);
        let (result, fake) = read(allowed(), usage, "acme", today);
        let month = result.expect("a month");
        assert_eq!((month.from.as_str(), month.to.as_str()), (from, today));
        let path = format!("GET /v1/analytics/usage?groupBy=day&from={from}&to={today}");
        assert_eq!(fake.3.borrow().clone(), vec![format!("GET {TENANT}"), path]);
    }
}

#[test]
fn rejects_missing_wrong_or_malformed_response() {
    let changes: [fn(&mut Value); 16] = [
        |u| *u = json!([]),
        |u| u["totals"] = json!([]),
        |u| u["totals"]["overspendPrevented"] = json!(false),
        |u| u["totals"]["overspendPrevented"]["calls"] = json!(-1),
        |u| drop(u.as_object_mut().expect("report").remove("scope")),
        |u| u["scope"] = json!("member"),
        |u| drop(u.as_object_mut().expect("report").remove("from")),
        |u| u["to"] = json!("2026-12-21"),
        |u| u["groupBy"] = json!("team"),
        |u| u["totals"]["calls"] = json!(-1),
        |u| u["totals"]["spentUsdDecimal"] = json!("NaN"),
        |u| u["totals"]["spentUsdDecimal"] = json!("1e-6"),
        |u| u["totals"]["spentUsdDecimal"] = json!("0.1234567"),
        |u| u["totals"]["overspendPrevented"]["amountUsdDecimal"] = json!(""),
        |u| drop(u.as_object_mut().expect("report").remove("totals")),
        |u| u["totals"]["spentUsdDecimal"] = json!(12.5),
    ];
    for change in changes {
        let mut usage = usage();
        change(&mut usage);
        let (result, fake) = read(allowed(), usage, "acme", "2026-12-22");
        assert_eq!(result, Err(Failure::InvalidResponse));
        let expected = vec![format!("GET {TENANT}"), format!("GET {PATH}")];
        assert_eq!(fake.3.borrow().clone(), expected);
    }
}
