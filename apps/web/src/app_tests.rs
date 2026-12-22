//! The app as a person uses it, in a window with no screen. The preview's sample chats stand in for Gateway.

use super::*;
use gpui_kit::{
    Bounds, ClipboardItem, Focusable as _, KeyUpEvent, Keystroke, Modifiers, Pixels, TestAppContext, VisualTestContext,
};

/// The app's window with the sample chats, and the composer focused.
fn preview(cx: &mut TestAppContext) -> (Entity<NexusWeb>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::composer::bind_keys(cx);
    });
    let mut app = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| NexusWeb::new(window, cx));
        app = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let app = app.expect("the window made the app");
    app.update(cx, |app, cx| app.start_preview(cx));
    draw(cx);
    (app, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

fn open_chat(app: &Entity<NexusWeb>, id: &str, cx: &mut VisualTestContext) {
    app.update(cx, |app, cx| app.open_chat(id.into(), cx));
    draw(cx);
}

fn draft(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string())
}

#[gpui_kit::test]
fn an_opened_chat_takes_typing_with_no_click_first(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    cx.simulate_keystrokes("a");
    assert_eq!(draft(&app, cx), "a", "a new chat");
    open_chat(&app, "preview-1", cx);
    cx.simulate_keystrokes("b");
    assert_eq!(draft(&app, cx), "b", "a chat from the list");
}

#[gpui_kit::test]
fn shift_enter_starts_a_line_and_enter_sends_both(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    cx.simulate_keystrokes("a shift-enter b");
    assert_eq!(draft(&app, cx), "a\nb");
    app.read_with(cx, |app, _| {
        assert!(app.open.messages.is_empty(), "Shift + Enter sends nothing")
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(draft(&app, cx), "");
    app.read_with(cx, |app, _| assert_eq!(app.open.messages[0].content, "a\nb"));
}

#[gpui_kit::test]
fn a_paste_keeps_its_line_breaks(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\n\nthree".into()));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" });
    assert_eq!(draft(&app, cx), "one\ntwo\n\nthree");
}

#[gpui_kit::test]
fn each_chat_keeps_its_own_unsent_text(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    cx.simulate_keystrokes("o n e");
    open_chat(&app, "preview-2", cx);
    assert_eq!(draft(&app, cx), "", "a draft stays with its chat");
    cx.simulate_keystrokes("t w o");
    open_chat(&app, "preview-1", cx);
    assert_eq!(draft(&app, cx), "one");
    open_chat(&app, "preview-2", cx);
    assert_eq!(draft(&app, cx), "two");
}

#[gpui_kit::test]
fn a_sent_draft_does_not_come_back(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    cx.simulate_keystrokes("o n e");
    open_chat(&app, "preview-2", cx);
    open_chat(&app, "preview-1", cx);
    cx.simulate_keystrokes("enter");
    open_chat(&app, "preview-2", cx);
    open_chat(&app, "preview-1", cx);
    assert_eq!(draft(&app, cx), "");
}

#[gpui_kit::test]
fn tab_leaves_the_message_and_enter_presses_what_it_reaches(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    cx.simulate_keystrokes("a tab");
    assert_eq!(draft(&app, cx), "a", "Tab types nothing");
    let focused = |cx: &mut VisualTestContext| {
        app.update_in(cx, |app, window, cx| app.composer.focus_handle(cx).is_focused(window))
    };
    assert!(!focused(cx));
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(cx), "Shift + Tab comes back");
    // Every control in turn: one of them is New session, which opens an empty chat.
    for _ in 0..12 {
        cx.simulate_keystrokes("tab");
        draw(cx);
        if focused(cx) {
            break;
        }
        // A press is the key's way down and up.
        let space = Keystroke::parse("space").expect("a key");
        cx.simulate_keystrokes("space");
        cx.simulate_event(KeyUpEvent { keystroke: space });
        draw(cx);
        if app.read_with(cx, |app, _| app.open.id.is_none()) {
            return;
        }
        cx.simulate_keystrokes("escape");
        draw(cx);
    }
    panic!("Tab never reached New session");
}

#[gpui_kit::test]
fn a_press_elsewhere_or_escape_closes_the_person_menu(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    let person = bounds("person", cx).center();
    let menu = |cx: &mut VisualTestContext| app.read_with(cx, |app, _| app.shell.person_menu);
    for close in ["elsewhere", "its own row", "escape"] {
        cx.simulate_click(person, Modifiers::default());
        draw(cx);
        assert!(menu(cx), "a click on the row opens it");
        match close {
            "elsewhere" => {
                let greeting = bounds("greeting", cx).center();
                cx.simulate_click(greeting, Modifiers::default());
            }
            "its own row" => cx.simulate_click(person, Modifiers::default()),
            _ => cx.simulate_keystrokes("escape"),
        }
        draw(cx);
        assert!(!menu(cx), "{close} closes it");
    }
}
