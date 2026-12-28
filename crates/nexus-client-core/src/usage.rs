//! The read-only organization Usage totals for the current UTC month.
//!
//! A read checks the caller's UTC date first, then asks [`crate::account::TENANT`] who is signed in. It sends the
//! usage read only when the tenant has a nonempty `id`, `org` matches its nonempty `slug` exactly (or its `id` when it
//! has no slug), and `permissions` names [`READ_ALL`]. It accepts only the `org` scope and the requested UTC month.

use serde_json::Value;

use crate::account::TENANT;
use crate::http::{Http, Method, call};

/// `GET`: the usage report. The caller adds `?groupBy=day&from=...&to=...`.
pub const USAGE: &str = "/v1/analytics/usage";
/// The permission in `GET /v1/tenants/me` that allows an organization's usage.
pub const READ_ALL: &str = "spend.read_all";

/// Exact spend text and call count. `None` is missing data, not zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub spent_usd_decimal: Option<String>,
    pub calls: Option<u64>,
}

/// What spend limits stopped: call count and exact amount text. `None` is missing data, not zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverspendPrevented {
    pub calls: Option<u64>,
    pub amount_usd_decimal: Option<String>,
}

/// One organization's usage for the requested UTC month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Month {
    pub from: String,
    pub to: String,
    pub totals: Totals,
    pub overspend_prevented: Option<OverspendPrevented>,
}

/// Why a month read did not return data.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// The tenant identity, requested organization, or permission did not allow the read.
    Denied,
    /// The requested date or the usage answer was invalid.
    InvalidResponse,
    /// Gateway's answer or the transport failed.
    Gateway(crate::Error),
}

/// Read the requested UTC month's organization usage totals for `org`.
///
/// `org` is the address's organization. It never grants access; [`crate::account::TENANT`] decides.
/// `today` is the caller's current UTC calendar date (`YYYY-MM-DD`), for example from the browser's clock.
pub async fn month<H: Http>(http: &H, org: &str, today: &str) -> std::result::Result<Month, Failure> {
    let from = month_start(today).ok_or(Failure::InvalidResponse)?;
    let account = call(http, Method::GET, TENANT, None).await.map_err(Failure::Gateway)?;
    authorize(&account, org)?;
    let path = format!("{USAGE}?groupBy=day&from={from}&to={today}");
    let answer = call(http, Method::GET, &path, None).await.map_err(Failure::Gateway)?;
    read_month(&answer, &from, today)
}

fn month_start(today: &str) -> Option<String> {
    let digits = |text: &str, width| -> Option<u32> {
        if text.len() != width || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse().ok()
    };
    let (year, rest) = today.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let year = digits(year, 4)?;
    let month = digits(month, 2)?;
    let day = digits(day, 2)?;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (year != 0 && (1..=last).contains(&day)).then(|| format!("{year:04}-{month:02}-01"))
}

fn authorize(account: &Value, org: &str) -> Result<(), Failure> {
    let tenant = account.get("tenant").ok_or(Failure::Denied)?;
    let id = tenant["id"].as_str().ok_or(Failure::Denied)?;
    // Only an absent or empty slug permits the stable ID. Never normalize an identity to make it match.
    let address = match tenant.get("slug") {
        None => id,
        Some(Value::String(slug)) if slug.is_empty() => id,
        Some(Value::String(slug)) => slug.as_str(),
        Some(_) => return Err(Failure::Denied),
    };
    if id.is_empty() || id.trim() != id || org.trim() != org || address != org {
        return Err(Failure::Denied);
    }
    let permissions = account["permissions"].as_array().ok_or(Failure::Denied)?;
    if !permissions.iter().all(Value::is_string) || !permissions.iter().any(|p| p == READ_ALL) {
        return Err(Failure::Denied);
    }
    Ok(())
}

fn read_month(answer: &Value, from: &str, to: &str) -> Result<Month, Failure> {
    let totals = &answer["totals"];
    if answer["scope"] != "org"
        || answer["from"] != from
        || answer["to"] != to
        || answer["groupBy"] != "day"
        || !totals.is_object()
    {
        return Err(Failure::InvalidResponse);
    }
    let overspend_prevented = match totals.get("overspendPrevented") {
        None | Some(Value::Null) => None,
        Some(value) if value.is_object() => Some(OverspendPrevented {
            calls: count(value, "calls")?,
            amount_usd_decimal: decimal(value, "amountUsdDecimal")?,
        }),
        Some(_) => return Err(Failure::InvalidResponse),
    };
    Ok(Month {
        from: from.to_string(),
        to: to.to_string(),
        totals: Totals {
            spent_usd_decimal: decimal(totals, "spentUsdDecimal")?,
            calls: count(totals, "calls")?,
        },
        overspend_prevented,
    })
}

fn count(value: &Value, key: &str) -> Result<Option<u64>, Failure> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or(Failure::InvalidResponse),
    }
}

fn decimal(value: &Value, key: &str) -> Result<Option<String>, Failure> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if exact_decimal(text) => Ok(Some(text.clone())),
        Some(_) => Err(Failure::InvalidResponse),
    }
}

// Match the kit's exact amounts: whole dollars or up to six fractional digits.
fn exact_decimal(text: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    match unsigned.split_once('.') {
        Some((whole, fraction)) => digits(whole) && fraction.len() <= 6 && digits(fraction),
        None => digits(unsigned),
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
