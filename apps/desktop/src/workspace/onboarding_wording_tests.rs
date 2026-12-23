use super::{PLAN_FOOT, PLAN_HEADING, PLAN_LEDE, SETUP_TITLE};
use gpui_kit::TestAppContext;

fn sentences(text: &str) -> Vec<&str> {
    text.split_inclusive(['.', '?', ':'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

#[test]
fn the_plan_step_says_it_is_also_where_the_coding_agent_is_set_up() {
    assert!(PLAN_HEADING.contains("coding agent"));
    for agent in ["Claude Code", "Codex", "Antigravity"] {
        assert!(PLAN_LEDE.contains(agent), "names {agent}");
    }
    assert!(PLAN_LEDE.contains("install"));
}

#[test]
fn the_plan_step_explains_who_pays_without_the_word_auto() {
    assert!(!PLAN_LEDE.contains("Auto") && !PLAN_FOOT.contains("Auto"));
    assert!(PLAN_LEDE.contains("your plan pays"));
    assert!(PLAN_FOOT.contains("Nexus credits"));
    assert!(PLAN_FOOT.contains("paid per call"));
}

#[test]
fn each_way_on_says_what_it_does_to_the_first_answer_and_the_checklist() {
    // The button is named the way its label reads, so the person can match the line to it.
    assert!(PLAN_FOOT.contains("\u{201c}Use credits for now\u{201d}"));
    assert!(PLAN_FOOT.contains("Desktop setup list"));
    assert!(!PLAN_FOOT.contains("Finish setup"));
}

#[test]
fn the_desktop_sidebar_checklist_is_named_for_desktop_setup() {
    assert_eq!(SETUP_TITLE, "Desktop setup");
    assert!(!SETUP_TITLE.contains("Finish"));
}

#[gpui_kit::test]
fn the_desktop_checklist_title_fits_the_sidebar_row(cx: &mut TestAppContext) {
    let (workspace, cx) =
        crate::workspace::gateway_chat::tests::fixture(cx, &crate::workspace::gateway_chat::tests::Probe::new());
    workspace.update_in(cx, |workspace, _, _| {
        workspace.sidebar.open = true;
        workspace.onboarding.state = Some(crate::onboarding::State {
            done: true,
            skipped: vec![crate::onboarding::Step::Plan],
            ..Default::default()
        });
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let width = cx.update(|window, _| {
        super::super::code_title::title_fit::text_width(window, SETUP_TITLE, 13., None, gpui_kit::FontWeight::NORMAL)
    });
    let title = cx
        .debug_bounds("finish-setup-title")
        .expect("the Desktop setup title draws");
    let row = cx.debug_bounds("finish-setup").expect("the Desktop setup row draws");
    assert!(
        width <= f32::from(title.size.width) + 1.,
        "the title clips: {width}px in {:?}",
        title.size
    );
    assert!(
        title.left() >= row.left() && title.right() <= row.right(),
        "the title stays inside its row"
    );
}

#[test]
fn the_plan_step_sentences_stay_short() {
    for text in [PLAN_HEADING, PLAN_LEDE, PLAN_FOOT] {
        for sentence in sentences(text) {
            assert!(sentence.split_whitespace().count() <= 20, "too long: {sentence}");
        }
    }
}
