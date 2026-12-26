//! The start card's "Runs on" chip and "Don't ask again" menu, drawn: what they show and what each pick sends.
use nexus_workbench::event::{PermissionMode, SessionAgent};
use nexus_workbench::linked::cloud::Location;
use nexus_workbench::session_choice::StartChoice;

use super::*;

fn start_choice(location: Option<Location>, cloud: bool) -> StartChoice {
    StartChoice {
        id: "c_1".into(),
        title: "Run the e2e suite".into(),
        prompt: "Run the e2e suite".into(),
        agent: SessionAgent::Codex,
        via: None,
        model: None,
        permission_mode: PermissionMode::Default,
        workspace: "/a/very/long/path/to/the/projects/folder/of/this/person/that/runs/past/the/card/edge/repo".into(),
        can_remember: true,
        cross_project: false,
        review: None,
        location,
        cloud,
    }
}

fn start(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, location: Option<Location>, cloud: bool) {
    cx.update(|_, cx| cx.set_reduce_motion(true));
    workspace.update(cx, |workspace, _| {
        let choices = &mut workspace.projects[0].sessions[0].start_choices;
        choices.push(start_choice(location, cloud));
    });
    draw(cx);
    present(cx);
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let point = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
        .center();
    cx.simulate_click(point, Modifiers::none());
    draw(cx);
    present(cx);
}

/// The line beside the chip keeps to one row: no taller than the 28px chip, where two rows of text would be.
fn assert_one_row(cx: &mut VisualTestContext) {
    let height =
        |cx: &mut VisualTestContext, selector| f32::from(cx.debug_bounds(selector).expect("drawn").size.height);
    let (line, chip) = (height(cx, "start-runs-on-line"), height(cx, "start-runs-on"));
    assert!(line <= chip, "the line is {line}px, the chip {chip}px");
}

#[gpui_kit::test]
fn a_press_right_after_the_card_came_up_starts_nothing(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        workspace.update(cx, |workspace, _| {
            let choices = &mut workspace.projects[0].sessions[0].start_choices;
            choices.push(start_choice(None, false));
        });
        cx.run_until_parked();
        dirty(cx);
        present(cx);
        for button in ["start-new", "start-here"] {
            let point = cx.debug_bounds(button).expect("drawn").center();
            cx.simulate_click(point, Modifiers::none());
            dirty(cx);
            present(cx);
        }
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[test]
fn a_hidden_character_shows_in_what_a_start_card_says() {
    let mut choice = start_choice(None, false);
    choice.title = "Run\u{200B} the suite".into();
    choice.prompt = "Run it, \u{2066}then push".into();
    let (title, prompt) = crate::workspace::session_start::words(&choice);
    assert_eq!(title, "Run⟨U+200B⟩ the suite");
    assert_eq!(prompt, "Run it, ⟨U+2066⟩then push");
}

/// × is the card's way out: it closes the request before the card is armed, and while an answer hangs on "Saving…".
#[gpui_kit::test]
fn close_ends_the_request_before_arming_and_while_an_answer_hangs(cx: &mut TestAppContext) {
    let answers = with_runner(cx, true, |workspace, cx, _| {
        cx.update(|_, cx| cx.set_reduce_motion(true));
        workspace.update(cx, |workspace, _| {
            let lead = &mut workspace.projects[0].sessions[0];
            for id in ["c_1", "c_2"] {
                lead.start_choices.push(StartChoice {
                    id: id.into(),
                    title: "Run the e2e suite".into(),
                    prompt: "Run the e2e suite".into(),
                    agent: SessionAgent::Codex,
                    via: None,
                    model: None,
                    permission_mode: PermissionMode::Default,
                    workspace: "/repo".into(),
                    can_remember: true,
                    cross_project: false,
                    review: None,
                    location: Some(Location::Local),
                    cloud: false,
                });
            }
        });
        // Drawn inside key dispatch, never presented: the answers are not armed, so Esc answers nothing.
        dirty(cx);
        cx.simulate_keystrokes("escape");
        let close = cx.debug_bounds("start-dismiss").expect("× is drawn").center();
        cx.simulate_click(close, Modifiers::none());
        cx.run_until_parked();
        // The host removes the first request; the second card arms and its answer hangs.
        workspace.update(cx, |workspace, _| {
            workspace.projects[0].sessions[0].start_choices.remove(0);
        });
        draw(cx);
        present(cx);
        click(cx, "start-new");
        let close = cx.debug_bounds("start-dismiss").expect("× is drawn").center();
        cx.simulate_click(close, Modifiers::none());
        cx.run_until_parked();
    });
    assert_eq!(
        answers,
        vec![
            json!({"threadId":"lead","requestId":"c_1"}),
            json!({"threadId":"lead","requestId":"c_2","choice":"new","remember":false,"location":"local"}),
            json!({"threadId":"lead","requestId":"c_2"}),
        ]
    );
}

#[gpui_kit::test]
fn a_cloud_request_opens_on_cloud_and_new_session_sends_it(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        start(&workspace, cx, Some(Location::Cloud), true);
        assert!(
            cx.debug_bounds("start-runs-on").is_some(),
            "the chip replaces the place line"
        );
        assert_one_row(cx);
        click(cx, "start-new");
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"c_1","choice":"new","remember":false,"location":"cloud"})]
    );
}

#[gpui_kit::test]
fn this_computer_picked_on_the_chip_starts_it_here(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        start(&workspace, cx, Some(Location::Cloud), true);
        let chip = cx.debug_bounds("start-runs-on").unwrap().center();
        cx.simulate_mouse_down(chip, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(chip, MouseButton::Left, Modifiers::none());
        draw(cx);
        assert!(cx.debug_bounds("start-runs-on-cloud").is_some(), "Cloud can be picked");
        click(cx, "start-runs-on-here");
        assert!(
            cx.debug_bounds("start-runs-on-here").is_none(),
            "a pick closes the menu"
        );
        // The long place line truncates on one row instead of wrapping.
        assert_one_row(cx);
        click(cx, "start-new");
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"c_1","choice":"new","remember":false,"location":"local"})]
    );
}

#[gpui_kit::test]
fn with_cloud_closed_dont_ask_again_greys_cloud_and_saves_the_agents_place(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        start(&workspace, cx, Some(Location::Cloud), false);
        let button = cx.debug_bounds("start-options").unwrap().center();
        cx.simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(button, MouseButton::Left, Modifiers::none());
        draw(cx);
        present(cx);
        assert!(
            cx.debug_bounds("start-always-cloud-off").is_some(),
            "the cloud row stays, greyed"
        );
        assert!(cx.debug_bounds("start-always-cloud").is_none());
        click(cx, "start-always-cloud-off");
        click(cx, "start-always-agent");
    });
    assert_eq!(
        answers,
        vec![json!({
            "threadId":"lead","requestId":"c_1","choice":"new","remember":true,"location":"local","place":"agent"
        })]
    );
}

#[gpui_kit::test]
fn a_card_with_no_place_keeps_the_place_line_and_saves_only_whether(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        start(&workspace, cx, None, true);
        assert!(cx.debug_bounds("start-runs-on").is_none(), "no chip");
        let button = cx.debug_bounds("start-options").unwrap().center();
        cx.simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(button, MouseButton::Left, Modifiers::none());
        draw(cx);
        present(cx);
        assert!(cx.debug_bounds("start-always-agent").is_none());
        click(cx, "start-always-new");
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"c_1","choice":"new","remember":true})]
    );
}
