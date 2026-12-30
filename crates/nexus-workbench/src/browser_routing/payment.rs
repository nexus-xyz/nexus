//! Whether an agent's click can pay, on a browser with nobody to ask. Before `browser_click` on a machine's browser,
//! the page script probes the page (`window.__nxPreview.payment`): whether the control acts when clicked, whether it
//! is a link within the site, the visible fields, the visible frames and the address. [`hold`] holds the click only
//! on a page that takes payment details. The words on the control never count: "Buy now" or "Subscribe" on a
//! product page passes.

use serde_json::Value;

use super::fields::{self, Kind};

/// Why a click is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The page has a card field of its own.
    CardField,
    /// The page shows a payment service's card frame.
    CardFrame,
    /// The page is a hosted checkout, or a checkout address with a billing or card form.
    Checkout,
}

/// Frames that take card details: a host (or a parent domain of it) and a piece of the frame's path. Pricing tables,
/// buy buttons and express-pay buttons from the same services do not match.
const CARD_FRAMES: &[(&str, &str)] = &[
    ("js.stripe.com", "elements-inner-card"),
    ("js.stripe.com", "elements-inner-payment-"),
    ("js.stripe.com", "embedded-checkout"),
    ("checkout.stripe.com", "/"),
    ("braintreegateway.com", "hosted-fields-frame"),
    ("adyen.com", "securedfields"),
    ("checkout.com", "/frames/"),
];
/// Express-pay buttons whose path would otherwise match [`CARD_FRAMES`].
const EXPRESS_PATHS: &[&str] = &["payment-request", "express-checkout"];

/// Hosts that are a payment page as a whole.
const CHECKOUT_HOSTS: &[&str] = &["checkout.stripe.com", "buy.stripe.com", "invoice.stripe.com"];
/// Path segments that make an address a checkout page, when the page also has a billing or card form.
const CHECKOUT_SEGMENTS: &[&str] = &["checkout", "checkouts", "payment", "payments", "pay"];

/// Whether the click that `probe` describes is held, and why. `None` lets it through. A probe that is not an object
/// lets it through: the click then fails or passes on its own, as before the guard. On a payment page a link within
/// the site acts too, since a "Place order" link can submit the order from a script.
pub fn hold(probe: &Value) -> Option<Hold> {
    let acts = probe["acts"].as_bool() == Some(true) || probe["siteLink"].as_bool() == Some(true);
    if !acts {
        return None;
    }
    let fields = probe["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
    if fields.iter().any(|field| fields::classify(field) == Some(Kind::Card)) {
        return Some(Hold::CardField);
    }
    let frames = probe["frames"].as_array().map(Vec::as_slice).unwrap_or_default();
    if frames.iter().filter_map(Value::as_str).any(card_frame) {
        return Some(Hold::CardFrame);
    }
    let url = probe["url"].as_str().unwrap_or_default();
    (hosted_checkout(url) || (checkout_path(url) && fields.iter().any(payment_form))).then_some(Hold::Checkout)
}

/// The host of `url`, lowercase, and its path, lowercase.
fn split(url: &str) -> Option<(String, String)> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next()?.split(':').next()?.to_ascii_lowercase();
    let path = rest[end..]
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    Some((host, path))
}

/// Whether `host` is `domain` or under it.
fn within(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

fn card_frame(src: &str) -> bool {
    split(src).is_some_and(|(host, path)| {
        CARD_FRAMES
            .iter()
            .any(|(domain, piece)| within(&host, domain) && path.contains(piece))
            && !EXPRESS_PATHS.iter().any(|express| path.contains(express))
    })
}

fn hosted_checkout(url: &str) -> bool {
    split(url).is_some_and(|(host, _)| CHECKOUT_HOSTS.contains(&host.as_str()))
}

fn checkout_path(url: &str) -> bool {
    split(url).is_some_and(|(_, path)| path.split('/').any(|segment| CHECKOUT_SEGMENTS.contains(&segment)))
}

/// Whether a field belongs to a billing or card form: its autofill names a billing section or a card detail.
fn payment_form(field: &Value) -> bool {
    field["autocomplete"]
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .any(|token| token.eq_ignore_ascii_case("billing") || token.to_ascii_lowercase().starts_with("cc-"))
}

#[cfg(test)]
#[path = "payment_tests.rs"]
mod tests;
