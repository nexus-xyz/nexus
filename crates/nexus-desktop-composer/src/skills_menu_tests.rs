//! The skills menu's keys and what it offers, without a window.

use nexus_client_core::skills::{Skill, Token, catalog, token};
use serde_json::json;

use super::{Complete, SkillsMenu};

fn list() -> Vec<Skill> {
    catalog(&json!({
        "own": {"skills": [{"name": "review"}, {"name": "twice"}]},
        "library": {"skills": [
            {"name": "release-notes", "scope": "team", "teamId": "t_1"},
            {"name": "twice", "duplicateName": true},
        ]},
    }))
    .expect("skills")
}

fn read() -> SkillsMenu {
    let mut menu = SkillsMenu::default();
    menu.landed(Ok(list()));
    menu
}

fn at(text: &str) -> Option<Token> {
    token(text, text.len())
}

fn picked(menu: &SkillsMenu, text: &str) -> Option<String> {
    match menu.complete(at(text)) {
        Complete::Pick(_, name) => Some(name),
        _ => None,
    }
}

#[test]
fn the_arrows_go_round_the_rows_and_a_new_word_starts_at_the_top() {
    let mut menu = read();
    let first = picked(&menu, "/").expect("a row");
    assert!(menu.step(at("/"), true));
    let second = picked(&menu, "/").expect("a row");
    assert_ne!(first, second);
    assert!(menu.step(at("/"), true));
    assert_eq!(
        picked(&menu, "/"),
        Some(first),
        "two rows: a name two skills have is not one"
    );
    assert!(menu.step(at("/"), false));
    assert_eq!(picked(&menu, "/rel").as_deref(), Some("release-notes"));
}

#[test]
fn enter_waits_for_the_list_and_keeps_its_meaning_without_a_match() {
    let mut menu = SkillsMenu::default();
    assert!(menu.unread());
    menu.loading = true;
    assert!(!menu.unread());
    assert_eq!(menu.complete(at("/re")), Complete::Waits);
    menu.landed(Err("busy".into()));
    assert_eq!(menu.complete(at("/re")), Complete::Waits);
    assert!(!menu.unread(), "a failure waits for Try again");
    let menu = read();
    assert_eq!(menu.complete(at("/zzz")), Complete::Closed);
    assert!(menu.shown(at("/zzz"), |_| None).is_none(), "it is only text");
    assert!(
        !read().dismiss(at("/zzz")),
        "Esc then stops an answer, as without a word"
    );
}

#[test]
fn escape_closes_the_menu_until_the_text_changes() {
    let mut menu = read();
    assert!(menu.dismiss(at("/re")));
    assert!(!menu.dismiss(at("/re")));
    assert_eq!(menu.complete(at("/re")), Complete::Closed);
    assert!(menu.shown(at("/re"), |_| None).is_none());
    menu.typed();
    assert!(menu.shown(at("/re"), |_| None).is_some());
}

#[test]
fn the_menu_names_the_team_and_the_name_it_cannot_offer() {
    let shown = read()
        .shown(at("/"), |id| (id == "t_1").then(|| "Payments".into()))
        .expect("the menu");
    assert!(
        shown
            .rows
            .iter()
            .any(|(name, whose, _)| name == "release-notes" && whose == "Payments")
    );
    assert_eq!(shown.blocked, ["twice"]);
}

#[test]
fn a_list_read_again_shows_the_last_one_meanwhile() {
    let mut menu = read();
    menu.loading = true;
    let shown = menu.shown(at("/"), |_| None).expect("the menu");
    assert!(!shown.loading && shown.rows.len() == 2);
    assert!(menu.shown(at("/zzz"), |_| None).is_none(), "it is only text");
    assert_eq!(menu.complete(at("/zzz")), Complete::Closed, "Enter sends it");
}
