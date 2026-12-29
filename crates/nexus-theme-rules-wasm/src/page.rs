//! The page notice ([`nexus_theme_rules::page_notice`]) as JSON, in the TypeScript port's terms: a page is
//! `{ theme, name, hash, url, onStart }`, an answer `"agreed"` or `"not_now"`, an arrival `"picked"` or `"synced"`, and a
//! decision `"nothing"`, `"open"`, `"ask"`, `"offer"` or `"closed"`.

use nexus_theme_rules::page_notice::{self, Answer, Arrival, Decision, ThemePage};
use serde_json::{Value, json};

/// The page of `theme` (as the account keeps it) under `id`, or `null`.
pub fn theme_page(id: &str, theme: &Value) -> Value {
    ThemePage::of(id, theme).map_or(Value::Null, |page| to_json(&page))
}

fn to_json(page: &ThemePage) -> Value {
    json!({ "theme": page.theme, "name": page.name, "hash": page.hash, "url": page.url, "onStart": page.on_start })
}

/// A page as [`theme_page`] gave it, or `None` for anything else.
fn from_json(page: &Value) -> Option<ThemePage> {
    let text = |key: &str| page.get(key).and_then(Value::as_str).map(str::to_string);
    Some(ThemePage {
        theme: text("theme")?,
        name: text("name")?,
        hash: text("hash")?,
        url: text("url")?,
        on_start: page.get("onStart")?.as_bool()?,
    })
}

/// The page's host, as the notice shows it, or `""` for something that is no page.
pub fn page_host(page: &Value) -> String {
    from_json(page).map(|page| page.host()).unwrap_or_default()
}

/// What to do about `page` (`null`: none). An answer or arrival the rules do not know counts as none, and as `synced`.
pub fn decide(page: &Value, trusted: bool, answer: &str, arrival: &str) -> &'static str {
    let answer = match answer {
        "agreed" => Some(Answer::Agreed),
        "not_now" => Some(Answer::NotNow),
        _ => None,
    };
    let arrival = if arrival == "picked" {
        Arrival::Picked
    } else {
        Arrival::Synced
    };
    match page_notice::decide(from_json(page).as_ref(), trusted, answer, arrival) {
        Decision::Nothing => "nothing",
        Decision::Open => "open",
        Decision::Ask => "ask",
        Decision::Offer => "offer",
        Decision::Closed => "closed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(on_start: Option<bool>) -> Value {
        let mut focus = json!({ "tool": "browser", "url": "https://Arxiv.org./list/cs.AI/recent?q=1" });
        if let Some(open) = on_start {
            focus["openOnStart"] = json!(open);
        }
        json!({ "version": 1, "name": "Research", "layout": { "focus": focus } })
    }

    #[test]
    fn a_page_goes_out_and_comes_back_as_the_rules_have_it() {
        let page = theme_page("custom-research", &theme(None));
        assert_eq!(page["name"], "Research");
        assert_eq!(page["onStart"], true);
        assert_eq!(from_json(&page), ThemePage::of("custom-research", &theme(None)));
        assert_eq!(page_host(&page), "arxiv.org");
        assert_eq!(theme_page("plain", &json!({ "name": "Plain" })), Value::Null);
        assert_eq!(page_host(&Value::Null), "");
    }

    #[test]
    fn decides_as_the_rules_do() {
        let page = theme_page("custom-research", &theme(None));
        let later = theme_page("custom-research", &theme(Some(false)));
        assert_eq!(decide(&Value::Null, false, "", "picked"), "nothing");
        assert_eq!(decide(&page, true, "", "synced"), "open");
        assert_eq!(decide(&page, false, "agreed", "synced"), "open");
        assert_eq!(decide(&page, false, "", "picked"), "ask");
        assert_eq!(decide(&page, false, "not_now", "picked"), "ask");
        assert_eq!(decide(&page, false, "", "synced"), "offer");
        assert_eq!(decide(&page, false, "not_now", "synced"), "closed");
        assert_eq!(decide(&later, false, "", "synced"), "nothing");
        assert_eq!(decide(&later, false, "", "picked"), "ask");
    }
}
