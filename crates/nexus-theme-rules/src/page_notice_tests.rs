use serde_json::{Value, json};

use super::*;

fn theme(url: &str, on_start: Option<bool>) -> Value {
    let mut focus = json!({ "tool": "browser", "url": url });
    if let Some(open) = on_start {
        focus["openOnStart"] = json!(open);
    }
    json!({ "version": 1, "name": "Research", "dark": { "nx-bg": "#000000" }, "layout": { "focus": focus } })
}

fn page(url: &str) -> ThemePage {
    ThemePage::of("custom-research", &theme(url, None)).expect("a page")
}

#[test]
fn a_theme_without_a_page_asks_nothing() {
    let plain = json!({ "version": 1, "name": "Plain", "layout": { "focus": { "tool": "terminal" } } });
    assert_eq!(ThemePage::of("custom-plain", &plain), None);
    assert_eq!(ThemePage::of("custom-plain", &json!({ "name": "Plain" })), None);
    for arrival in [Arrival::Picked, Arrival::Synced] {
        assert_eq!(decide(None, false, None, arrival), Decision::Nothing);
    }
}

#[test]
fn only_nexus_and_verified_catalog_themes_are_trusted() {
    assert!(trusted(Some("nexus")) && trusted(Some("verified")));
    assert!(!trusted(Some("community")) && !trusted(Some("")) && !trusted(None));
}

#[test]
fn a_trusted_theme_opens_its_page_without_asking() {
    let page = page("https://arxiv.org/list/cs.AI/recent");
    for arrival in [Arrival::Picked, Arrival::Synced] {
        assert_eq!(decide(Some(&page), true, None, arrival), Decision::Open);
    }
}

#[test]
fn the_first_pick_asks_and_an_agreed_page_opens() {
    let page = page("https://arxiv.org/list/cs.AI/recent");
    assert_eq!(decide(Some(&page), false, None, Arrival::Picked), Decision::Ask);
    for arrival in [Arrival::Picked, Arrival::Synced] {
        assert_eq!(
            decide(Some(&page), false, Some(Answer::Agreed), arrival),
            Decision::Open
        );
    }
}

#[test]
fn a_changed_page_is_a_new_question() {
    let first = page("https://arxiv.org/list/cs.AI/recent");
    let moved = page("https://arxiv.example/list");
    assert_ne!(first.hash, moved.hash);
    assert_ne!(first.url, moved.url);
    // Same page, new colours: a new version too.
    let mut recoloured = theme("https://arxiv.org/list/cs.AI/recent", None);
    recoloured["dark"]["nx-bg"] = json!("#111111");
    assert_ne!(
        ThemePage::of("custom-research", &recoloured).expect("a page").hash,
        first.hash
    );
}

#[test]
fn a_synced_theme_holds_its_page_until_the_person_opens_it() {
    let page = page("https://arxiv.org/list/cs.AI/recent");
    assert_eq!(decide(Some(&page), false, None, Arrival::Synced), Decision::Offer);
    assert_eq!(
        decide(Some(&page), false, Some(Answer::NotNow), Arrival::Synced),
        Decision::Closed
    );
    // Picked by hand after Not now: asked again.
    assert_eq!(
        decide(Some(&page), false, Some(Answer::NotNow), Arrival::Picked),
        Decision::Ask
    );
}

#[test]
fn a_page_that_waits_for_the_browser_is_asked_on_a_pick_only() {
    let later = ThemePage::of("custom-research", &theme("https://arxiv.org/", Some(false))).expect("a page");
    assert!(!later.on_start);
    assert_eq!(decide(Some(&later), false, None, Arrival::Picked), Decision::Ask);
    assert_eq!(decide(Some(&later), false, None, Arrival::Synced), Decision::Nothing);
}

#[test]
fn the_notice_shows_the_host_and_never_the_path() {
    assert_eq!(page("https://Arxiv.org./list/cs.AI/recent?q=1#top").host(), "arxiv.org");
    assert_eq!(page("https://arxiv.org:8443/x").host(), "arxiv.org");
}
