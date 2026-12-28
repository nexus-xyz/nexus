use core::prelude::v1::test;

use super::*;
use crate::agent_questions::questions_of;
use serde_json::json;

fn questions() -> Vec<Question> {
    questions_of(&json!({ "questions": [
        { "question": "Which store?", "header": "Store", "options": [{ "label": "Redis" }, { "label": "Postgres" }] },
        { "question": "Which checks?", "header": "Checks", "multiSelect": true,
          "options": [{ "label": "Unit" }, { "label": "Browser" }] },
    ] }))
}

#[test]
fn a_single_choice_goes_on_and_a_multiple_choice_waits() {
    let (questions, mut draft) = (questions(), QuestionDraft::default());
    assert!(draft.pick(&questions[0], "Redis".into()));
    assert!(draft.pick(&questions[0], "Postgres".into()));
    assert!(!draft.pick(&questions[1], "Unit".into()));
    assert!(!draft.pick(&questions[1], "Browser".into()));
    assert!(!draft.pick(&questions[1], "Unit".into()), "a second pick takes it back");
    let values = draft.values(&questions, |_| String::new());
    assert_eq!(values, [vec!["Postgres".to_string()], vec!["Browser".to_string()]]);
}

#[test]
fn your_own_words_replace_a_single_choice() {
    let (questions, mut draft) = (questions(), QuestionDraft::default());
    draft.pick(&questions[0], "Redis".into());
    draft.own(&questions[0], true);
    let values = draft.values(&questions, |ix| if ix == 0 { "SQLite".into() } else { String::new() });
    assert_eq!(values[0], ["SQLite"]);
}

#[test]
fn enter_goes_on_only_with_an_answer_and_submits_from_the_review() {
    let (questions, mut draft) = (questions(), QuestionDraft::default());
    let values = |draft: &QuestionDraft| draft.values(&questions, |_| String::new());
    assert_eq!(draft.enter(&values(&draft)), None, "no answer yet");
    draft.pick(&questions[0], "Redis".into());
    assert_eq!(draft.enter(&values(&draft)), Some(QuestionAct::Next(0)));
    assert_eq!(QuestionDraft::next(&values(&draft), 0), Some(1));
    draft.step = 2;
    assert_eq!(draft.enter(&values(&draft)), Some(QuestionAct::Submit));
    // One question has no steps, so Enter submits it.
    let one = &questions[..1];
    let values = QuestionDraft::default().values(one, |_| String::new());
    assert_eq!(QuestionDraft::next(&values, 0), None);
    assert_eq!(QuestionDraft::default().enter(&values), Some(QuestionAct::Submit));
}

#[test]
fn a_number_picks_its_option_and_the_next_one_writes_your_own() {
    let (questions, draft) = (questions(), QuestionDraft::default());
    let values = draft.values(&questions, |_| String::new());
    let key = |key: &str| draft.key(key, &questions, &values);
    assert_eq!(key("2"), Some(Some(QuestionAct::Pick(0, "Postgres".into()))));
    assert_eq!(key("3"), Some(Some(QuestionAct::Write(0))));
    assert_eq!(key("4"), None);
    assert_eq!(key("0"), None);
    assert_eq!(key("right"), Some(Some(QuestionAct::Step(1))));
    assert_eq!(key("enter"), Some(None), "the card takes it, and nothing happens");
    assert_eq!(key("a"), None);
}
