//! Gateway's billing routes: the organization's balance and how it pays, its receipts, and the Stripe pages that take
//! a card or a payment.
//!
//! Each path is named once here. The caller sends the call with its own transport. The small answers (a Stripe link,
//! a purchase, a confirmed charge, the plan catalogue) have typed shapes that read leniently, as the desktop's billing
//! page read the raw JSON: a field that is missing or has the wrong type reads as absent ([`read`]). The full
//! `GET /v1/billing` answer and its receipts keep their shapes with the app, which reads them into what the page shows.

use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;

use crate::lenient::{lenient, objects};

/// `GET`: the organization's balance, how it pays and what it costs. Owners only.
pub const SUMMARY: &str = "/v1/billing";
/// `GET`: the plans Gateway sells ([`Plans`]).
pub const PLANS: &str = "/v1/billing/plans";
/// `GET`: the organization's payments and monthly invoices, newest first.
pub const RECEIPTS: &str = "/v1/billing/receipts";
/// `POST`: Stripe's page that saves a card ([`Link`]).
pub const PAYMENT_METHOD: &str = "/v1/billing/payment-method";
/// `POST`: confirm again, on session, the usage charge the bank wants the cardholder to approve ([`Confirmation`]).
pub const CONFIRM_PAYMENT: &str = "/v1/billing/confirm-payment";
/// `POST`: Stripe's customer portal (cards, billing details, tax IDs) ([`Link`]).
pub const PORTAL: &str = "/v1/billing/portal";
/// `POST`: buy credits (`amountUsd`) ([`Purchase`]).
pub const CREDITS: &str = "/v1/billing/credits";
/// `PUT`: auto top-up (`enabled`, and `belowUsd` and `addUsd` to change them).
pub const AUTO_TOPUP: &str = "/v1/billing/auto-topup";
/// `PUT`: paying after the fact on the card (`enabled`, and `limitUsd` to change the monthly usage limit).
pub const AFTER_THE_FACT: &str = "/v1/billing/after-the-fact";

/// `GET`: Stripe's page for one receipt ([`Link`]).
///
/// The id is encoded with only RFC 3986's unreserved characters left as they are, as the billing page always sent it.
pub fn receipt(id: &str) -> String {
    format!("{RECEIPTS}/{}", segment(id))
}

/// Read an answer into its shape. An answer that is not an object reads as the empty shape.
pub fn read<T: DeserializeOwned + Default>(answer: &Value) -> T {
    crate::lenient::read(answer)
}

/// A Stripe page to open in the browser: [`PAYMENT_METHOD`], [`PORTAL`] or a [`receipt`].
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Link {
    #[serde(default, deserialize_with = "lenient")]
    pub url: Option<String>,
}

/// `POST /v1/billing/confirm-payment`: `redirect` with the bank's page (`url`), else how the charge went
/// (`succeeded`, `processing`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Confirmation {
    #[serde(default, deserialize_with = "lenient")]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub url: Option<String>,
}

/// `POST /v1/billing/credits`: `credited` or `processing` with the amount, else Stripe's page to pay on (`url`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    #[serde(default, deserialize_with = "lenient")]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub url: Option<String>,
    /// A decimal string. An older Gateway sends a number, read here as its text.
    #[serde(default, deserialize_with = "money")]
    pub amount_usd: Option<String>,
}

/// `GET /v1/billing/plans`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Plans {
    #[serde(default, deserialize_with = "objects")]
    pub plans: Vec<Plan>,
}

/// One plan of [`Plans`]: only what tells whether any is on sale.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    #[serde(default, deserialize_with = "lenient")]
    pub plan: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub included_hours: Option<u64>,
}

// ------------------------------------------------------------------ Billing-only reads

/// Money as Gateway sends it: a decimal string, or a number from an older Gateway. Anything else reads as absent.
fn money<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::String(text) => Some(text),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    })
}

/// A path segment: every byte but RFC 3986's unreserved characters percent-encoded.
fn segment(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
#[path = "billing_tests.rs"]
mod tests;
