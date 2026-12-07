// Not `super::*`: GPUI's prelude has a `test` attribute of its own.
use super::{
    KEEP_PLANNING, MODES, PLAN_ANSWERS, PermissionMode, PermissionSuggestion, SessionAgent, Value, describe_all,
    mode_tip, mode_words, next_prompt_mode, next_step, plan_body, plan_title, question_answers, question_receipt,
    question_values, questions_of, receipt_rows,
};
use serde_json::json;

#[test]
fn private_answers_reach_the_agent_but_never_the_receipt() {
    let questions = questions_of(&json!({ "questions": [{ "id": "key", "question": "Key?", "isSecret": true }] }));
    assert!(questions[0].secret);
    let values = vec![vec!["private-test-value".to_string()]];
    assert_eq!(
        question_answers(&questions, &values),
        serde_json::Map::from_iter([("key".to_string(), json!(["private-test-value"]))])
    );
    assert_eq!(question_receipt(&questions, &values), "Private answer submitted");
}

#[test]
fn mixed_receipts_keep_ordinary_answers_and_redact_private_options_too() {
    let questions = questions_of(&json!({ "questions": [
        { "id": "name", "question": "Name?" },
        { "id": "key", "question": "Key?", "isSecret": true }
    ] }));
    let values = vec![vec!["Ada".into()], vec!["private-option".into(), "private-text".into()]];
    assert_eq!(
        question_receipt(&questions, &values),
        "Name?\nAda\n\nKey?\nPrivate answer submitted"
    );
    assert!(!questions[0].secret);
    let unflagged = questions_of(&json!({ "questions": [{ "question": "Name?", "isSecret": "true" }] }));
    assert!(!unflagged[0].secret);
}

/// A menu item's hover is `menu_hover`, which differs from the menu's own color in both themes: the Frost
/// board's selected-row ink, white at 8% in dark and black at 5% in light.
#[test]
fn a_menu_item_hover_shows_on_the_menu_in_both_themes() {
    use crate::palette::{Palette, ThemeChoice};
    use gpui_kit::{Hsla, StyleRefinement, WindowAppearance, rgba};

    for (choice, color) in [(ThemeChoice::Dark, 0xFFFFFF14), (ThemeChoice::Light, 0x0000000D)] {
        let palette = Palette::for_choice(choice, WindowAppearance::Light);
        let hover = super::menu_item_hover(StyleRefinement::default(), palette);
        let expected: Hsla = rgba(color).into();
        assert_eq!(hover.background, Some(expected.into()), "{choice:?}");
        assert_ne!(
            palette.menu, expected,
            "{choice:?}: the hover must differ from the menu"
        );
    }
}

/// JSON from text: `json!` with this much nesting reaches the macro recursion limit.
fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn next_goes_to_the_first_unanswered_question_then_the_review() {
    let answered = |picks: [bool; 3]| -> Vec<Vec<String>> {
        picks
            .iter()
            .map(|on| if *on { vec!["x".to_string()] } else { Vec::new() })
            .collect()
    };
    assert_eq!(next_step(&answered([true, false, false]), 0), 1);
    assert_eq!(next_step(&answered([true, true, false]), 0), 2);
    assert_eq!(next_step(&answered([true, true, true]), 0), 3);
    assert_eq!(next_step(&answered([false, false, false]), 2), 3);
}

#[test]
fn the_receipt_reads_back_as_one_row_per_question() {
    let questions = questions_of(&json!({ "questions": [
        { "question": "When?", "header": "Timing" }, { "question": "Where?" }
    ] }));
    assert_eq!(questions[0].header.as_deref(), Some("Timing"));
    let values = vec![vec!["Now".to_string()], vec!["Repo".to_string(), "Page".to_string()]];
    assert_eq!(
        receipt_rows(&questions, &question_receipt(&questions, &values)),
        Some(vec![
            ("When?".into(), "Now".into()),
            ("Where?".into(), "Repo, Page".into())
        ])
    );
    assert_eq!(
        receipt_rows(&questions[..1], "Now"),
        Some(vec![("When?".into(), "Now".into())])
    );
    assert_eq!(receipt_rows(&questions, "Something else"), None);
    assert_eq!(receipt_rows(&[], "Now"), None);
}

#[test]
fn answers_take_the_shape_each_agent_reads() {
    let input = parse(
        r#"{ "questions": [
                { "question": "Which?", "multiSelect": true, "options": [{ "label": "A" }, { "label": "B" }] },
                { "id": "q2", "question": "Name?", "options": [] }
            ]}"#,
    );
    let questions = questions_of(&input);
    assert_eq!(questions.len(), 2);
    let values = vec![
        question_values(&questions[0], &["A".into(), "B".into()], true, " C "),
        question_values(&questions[1], &[], true, "Ada"),
    ];
    let answers = question_answers(&questions, &values);
    assert_eq!(answers["Which?"], json!("A, B, C"));
    assert_eq!(answers["q2"], json!(["Ada"]));
    assert_eq!(question_receipt(&questions, &values), "Which?\nA, B, C\n\nName?\nAda");
}

#[test]
fn one_pick_with_your_own_words_drops_the_option() {
    let input = parse(r#"{ "questions": [{ "question": "Which?", "options": [{ "label": "A" }] }] }"#);
    let question = &questions_of(&input)[0];
    assert_eq!(
        question_values(question, &["A".into()], true, "Mine"),
        vec!["Mine".to_string()]
    );
    assert_eq!(
        question_values(question, &["A".into()], false, "Mine"),
        vec!["A".to_string()]
    );
}

#[test]
fn plans_read_by_their_heading() {
    assert_eq!(
        plan_title("\n# Plan: Add the dock\n\nSteps"),
        Some("Add the dock".into())
    );
    assert_eq!(plan_body("# Add the dock\n\n1. Read\n2. Write"), "1. Read\n2. Write");
    assert_eq!(plan_title(""), None);
}

#[test]
fn suggestions_read_in_plain_words() {
    let suggestion = |raw: Value| PermissionSuggestion {
        kind: "addRules".into(),
        label: "label".into(),
        raw,
    };
    let views = describe_all(&[
        suggestion(parse(
            r#"{ "type": "addRules", "destination": "session",
                    "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }] }"#,
        )),
        suggestion(parse(
            r#"{ "type": "addRules", "destination": "session",
                    "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }] }"#,
        )),
        suggestion(parse(r#"{ "type": "addRules", "behavior": "deny", "rules": [] }"#)),
        suggestion(parse(
            r#"{ "type": "addRules", "destination": "localSettings",
                    "rules": [{ "toolName": "Read", "ruleContent": "//home/ada/src/**" }] }"#,
        )),
    ]);
    assert_eq!(views.len(), 2);
    assert_eq!(views[0].title, "Commands starting with");
    assert_eq!(views[0].code.as_deref(), Some("npm test"));
    assert_eq!(views[0].scope, "For the rest of this session");
    assert_eq!(views[1].index, 3);
    assert_eq!(views[1].title, "Reading ~/src");
}

#[test]
fn a_plan_offers_the_canons_four_answers_each_setting_its_mode() {
    let labels: Vec<_> = PLAN_ANSWERS.iter().map(|(label, _)| *label).collect();
    assert_eq!(
        labels,
        [
            "Yes, and use auto mode",
            "Yes, auto-accept edits",
            "Yes, manually approve edits"
        ]
    );
    let modes: Vec<_> = PLAN_ANSWERS.iter().map(|(_, mode)| *mode).collect();
    assert_eq!(
        modes,
        [
            PermissionMode::Auto,
            PermissionMode::AcceptEdits,
            PermissionMode::Default
        ]
    );
    assert_eq!(KEEP_PLANNING, "No, keep planning");
}

#[test]
fn opencode_reads_its_modes_in_claudes_words() {
    // OpenCode now has real permission modes (no settings-only row), so it takes the default words.
    assert_eq!(
        mode_words(SessionAgent::Opencode, PermissionMode::Default),
        ("Manual", "Asks before each edit and command.")
    );
}

#[test]
fn mode_hint_marks_only_picks_that_need_a_restart() {
    use super::mode_restart_hint;
    use PermissionMode::{AcceptEdits, BypassPermissions, Default, Plan};

    let hint = |started, mode| mode_restart_hint(SessionAgent::Opencode, started, mode);
    assert_eq!(
        hint(Some(AcceptEdits), BypassPermissions).as_deref(),
        Some("Stop the session to use Bypass permissions.")
    );
    assert_eq!(
        hint(Some(AcceptEdits), Default).as_deref(),
        Some("Stop the session to use Manual.")
    );
    assert_eq!(hint(None, BypassPermissions), None);
    assert_eq!(
        hint(Some(AcceptEdits), Plan).as_deref(),
        Some("Stop the session to use Plan.")
    );
    assert_eq!(
        hint(Some(BypassPermissions), Plan).as_deref(),
        Some("Stop the session to use Plan.")
    );
    assert_eq!(hint(Some(Default), Plan), None);
    assert_eq!(hint(Some(Plan), Default), None);
    assert_eq!(hint(Some(AcceptEdits), AcceptEdits), None);
    assert_eq!(
        mode_restart_hint(SessionAgent::Codex, Some(Default), BypassPermissions),
        None
    );
}

#[test]
#[cfg(feature = "grok")]
fn grok_mode_hint_uses_the_pick_label() {
    assert_eq!(
        super::mode_restart_hint(SessionAgent::Grok, Some(PermissionMode::Default), PermissionMode::Auto).as_deref(),
        Some("Stop the session to use Auto.")
    );
}

#[test]
fn modes_read_in_claudes_words_and_order() {
    let names: Vec<_> = MODES.iter().map(|(_, name, _)| *name).collect();
    assert_eq!(names, ["Manual", "Accept edits", "Plan", "Auto", "Bypass permissions"]);
    assert_eq!(
        mode_words(SessionAgent::Claude, PermissionMode::Auto),
        ("Auto", "Runs without asking. A safety check reviews each action first.")
    );
    assert_eq!(
        mode_words(SessionAgent::Claude, PermissionMode::Default),
        ("Manual", "Asks before each edit and command.")
    );
    assert_eq!(
        mode_words(SessionAgent::Claude, PermissionMode::BypassPermissions).1,
        "Never asks. Use it only in a sandbox or a virtual machine."
    );
}

#[test]
fn codex_and_cursor_keep_their_own_words() {
    assert_eq!(
        mode_words(SessionAgent::Codex, PermissionMode::Default).0,
        "Ask for approval"
    );
    assert_eq!(
        mode_words(SessionAgent::Codex, PermissionMode::Auto).0,
        "Approve for me"
    );
    assert_eq!(
        mode_words(SessionAgent::Codex, PermissionMode::BypassPermissions).0,
        "Full access"
    );
    assert_eq!(mode_words(SessionAgent::Cursor, PermissionMode::AcceptEdits).0, "Agent");
    assert_eq!(
        mode_words(SessionAgent::Cursor, PermissionMode::Plan).1,
        "Writes a plan you review before any code."
    );
}

#[test]
fn only_agents_without_auto_have_an_unavailable_mode_hint() {
    for agent in SessionAgent::ALL.iter().copied() {
        let behavior = nexus_workbench::harness::harness(agent);
        for (mode, ..) in MODES {
            let disabled = mode == PermissionMode::Auto && !behavior.offered_modes().contains(&mode);
            let hint = super::unavailable_mode_hint(agent, mode);
            assert_eq!(hint.is_some(), disabled, "{agent:?} {mode:?}");
            if disabled {
                assert_eq!(hint, behavior.no_auto_reason());
            }
        }
    }
    assert_eq!(
        super::permission_copy(SessionAgent::Cursor, PermissionMode::AcceptEdits).0,
        "Agent"
    );
    assert_eq!(
        super::permission_copy(SessionAgent::Cursor, PermissionMode::Plan).0,
        "Plan"
    );
}

#[test]
fn the_mode_tooltip_names_the_mode() {
    assert_eq!(super::mode_tip_with_shift_tab("Auto", true), "Mode · Auto · ⇧Tab");
    assert_eq!(super::mode_tip_with_shift_tab("Auto", false), "Mode · Auto");
}

#[test]
fn the_mode_chip_names_the_mode_except_bypass() {
    assert!(super::mode_chip_names(PermissionMode::Auto, false, false));
    assert!(super::mode_chip_names(PermissionMode::AcceptEdits, false, false));
    // Bypass permissions shows only its red icon.
    assert!(!super::mode_chip_names(PermissionMode::BypassPermissions, false, false));
    // The agent's default mode and a compact composer show only the icon.
    assert!(!super::mode_chip_names(PermissionMode::Auto, true, false));
    assert!(!super::mode_chip_names(PermissionMode::Auto, false, true));
}

#[test]
fn shift_tab_cycles_in_menu_order_and_skips_bypass() {
    let every = MODES.map(|(mode, ..)| mode);
    // Same order as Mod+Alt+Shift+A (`cycle::CYCLED_MODES`): Default → Auto → Accept edits → Plan.
    assert_eq!(
        next_prompt_mode(PermissionMode::Default, &every),
        Some(PermissionMode::Auto)
    );
    assert_eq!(
        next_prompt_mode(PermissionMode::Auto, &every),
        Some(PermissionMode::AcceptEdits)
    );
    assert_eq!(
        next_prompt_mode(PermissionMode::AcceptEdits, &every),
        Some(PermissionMode::Plan)
    );
    assert_eq!(
        next_prompt_mode(PermissionMode::BypassPermissions, &every),
        Some(PermissionMode::Default)
    );
    // Cursor's two.
    let cursor = [PermissionMode::AcceptEdits, PermissionMode::Plan];
    assert_eq!(
        next_prompt_mode(PermissionMode::Plan, &cursor),
        Some(PermissionMode::AcceptEdits)
    );
    // One mode: nothing to move to.
    assert_eq!(next_prompt_mode(PermissionMode::Plan, &[PermissionMode::Plan]), None);
}
