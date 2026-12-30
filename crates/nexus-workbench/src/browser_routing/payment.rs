//! Whether an agent's click can pay, on a browser with nobody to ask. Before `browser_click` on a machine's browser,
//! the page script probes the page (`window.__nxPreview.payment`): whether the control acts when clicked, the visible
//! fields, the visible frames and the address. [`hold`] holds the click only on a page that takes payment details
//! or is a checkout page. The words on the control never count: "Buy now" or "Subscribe" on a product page passes.

use serde_json::Value;

use super::fields::{self, Kind};

/// Why a click is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The page has a card field of its own.
    CardField,
    /// The page shows a payment service's card frame.
    CardFrame,
    /// The address is a checkout page.
    Checkout,
}

/// Hosts whose frames take card details. A frame from a host that also draws express-pay buttons on product pages
/// counts only when its path is not one of those buttons ([`EXPRESS_PATHS`]).
const CARD_FRAME_HOSTS: &[&str] = &[
    "js.stripe.com",
    "checkout.stripe.com",
    "assets.braintreegateway.com",
    "web.squarecdn.com",
    "pci-connect.squareup.com",
    "js.checkout.com",
    "checkoutshopper-live.adyen.com",
    "checkoutshopper-test.adyen.com",
];
const EXPRESS_PATHS: &[&str] = &["payment-request", "express-checkout"];

/// Hosts that are a payment page as a whole.
const CHECKOUT_HOSTS: &[&str] = &["checkout.stripe.com", "buy.stripe.com", "invoice.stripe.com"];
/// Path segments that make an address a checkout page.
const CHECKOUT_SEGMENTS: &[&str] = &["checkout", "checkouts", "payment", "payments", "pay"];

/// Whether the click that `probe` describes is held, and why. `None` lets it through. A probe that is not an object
/// lets it through: the click then fails or passes on its own, as before the guard.
pub fn hold(probe: &Value) -> Option<Hold> {
    if probe["acts"].as_bool() != Some(true) {
        return None;
    }
    let fields = probe["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
    if fields.iter().any(|field| fields::classify(field) == Some(Kind::Card)) {
        return Some(Hold::CardField);
    }
    let frames = probe["frames"].as_array().map(Vec::as_slice).unwrap_or_default();
    if frames
        .iter()
        .filter_map(Value::as_str)
        .any(card_frame)
    {
        return Some(Hold::CardFrame);
    }
    probe["url"]
        .as_str()
        .is_some_and(checkout_page)
        .then_some(Hold::Checkout)
}

/// The host of `url`, lowercase, and its path.
fn split(url: &str) -> Option<(String, &str)> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = authority.rsplit('@').next()?.split(':').next()?.to_ascii_lowercase();
    let path = rest[end..].split(['?', '#']).next().unwrap_or_default();
    Some((host, path))
}

fn card_frame(src: &str) -> bool {
    split(src).is_some_and(|(host, path)| {
        CARD_FRAME_HOSTS.contains(&host.as_str()) && !EXPRESS_PATHS.iter().any(|express| path.contains(express))
    })
}

fn checkout_page(url: &str) -> bool {
    split(url).is_some_and(|(host, path)| {
        CHECKOUT_HOSTS.contains(&host.as_str())
            || path
                .split('/')
                .any(|segment| CHECKOUT_SEGMENTS.contains(&segment.to_ascii_lowercase().as_str()))
    })
}

#[cfg(test)]
#[path = "payment_tests.rs"]
mod tests;
