//! The app as a person uses it, in a window with no screen. The preview's sample chats stand in for Gateway.

use super::*;
use gpui_kit::{
    Bounds, ClipboardItem, ClipboardReadError, Focusable as _, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels,
    TestAppContext, VisualTestContext, point,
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

/// A chat with `count` messages, each one line.
fn long_chat(app: &Entity<NexusWeb>, count: usize, cx: &mut VisualTestContext) {
    app.update(cx, |app, cx| {
        app.open.messages = (0..count)
            .map(|index| Message {
                role: if index % 2 == 0 { "user" } else { "assistant" }.into(),
                content: format!("Message {index}"),
            })
            .collect();
        app.transcript.show(app.open.rows());
        cx.notify();
    });
    draw(cx);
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
fn messages_line_up_with_the_composer(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    let message = bounds("message-0", cx);
    let composer = bounds("composer-surface", cx);
    assert_eq!(message.center().x, composer.center().x);
}

#[gpui_kit::test]
fn a_person_can_copy_what_they_wrote(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    let question = bounds("message-0", cx);
    // The bubble hugs the column's right edge, over its row of actions; the drag stays on its one line.
    let at = |x: f32| point(question.right() - px(x), question.bottom() - px(28. + 4. + 8. + 11.));
    cx.simulate_mouse_down(at(120.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(60.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(60.), MouseButton::Left, Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" });
    let copied = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert!(
        !copied.is_empty() && "What should we ship first in launch week?".contains(&copied),
        "got {copied:?}"
    );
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

#[gpui_kit::test]
fn a_chat_that_loads_shows_grey_lines_not_the_greeting(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    assert!(cx.debug_bounds("greeting").is_some(), "a new chat greets");
    app.update(cx, |app, _| app.preview = false);
    open_chat(&app, "far-away", cx);
    assert!(cx.debug_bounds("greeting").is_none());
    assert!(cx.debug_bounds("loading").is_some());
    app.update(cx, |app, cx| {
        app.open.loading = false;
        cx.notify();
    });
    draw(cx);
    assert!(
        cx.debug_bounds("greeting").is_none(),
        "a chat that did not load is not a new chat"
    );
}

#[gpui_kit::test]
fn a_long_chat_opens_at_its_end_and_draws_only_what_shows(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    long_chat(&app, 500, cx);
    let transcript = bounds("transcript", cx);
    let last = cx.debug_bounds("message-499").expect("the last message shows");
    assert!(last.bottom() <= transcript.bottom() + px(1.));
    assert!(
        cx.debug_bounds("message-0").is_none(),
        "a message far above is not drawn"
    );
}

#[gpui_kit::test]
fn an_answer_that_grows_leaves_a_reader_in_place(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    long_chat(&app, 100, cx);
    let grow = |cx: &mut VisualTestContext| {
        for _ in 0..20 {
            app.update(cx, |app, cx| {
                app.open
                    .streaming
                    .get_or_insert_default()
                    .push_str("One more line.\n\n");
                app.transcript.changed(app.open.rows());
                cx.notify();
            });
            draw(cx);
        }
    };
    let bottom = |cx: &mut VisualTestContext| {
        let answer = cx.debug_bounds("message-100")?;
        Some(answer.bottom() <= bounds("transcript", cx).bottom() + px(1.))
    };
    grow(cx);
    assert_eq!(bottom(cx), Some(true), "at the end, the answer's last line shows");
    app.update_in(cx, |app, window, cx| {
        app.composer.update(cx, |field, cx| field.focus(window, cx))
    });
    cx.simulate_keystrokes("pageup pageup");
    draw(cx);
    let place = app.read_with(cx, |app, _| app.transcript.list.logical_scroll_top());
    grow(cx);
    let after = app.read_with(cx, |app, _| app.transcript.list.logical_scroll_top());
    assert_eq!(
        (place.item_ix, place.offset_in_item),
        (after.item_ix, after.offset_in_item)
    );
    cx.simulate_keystrokes("pagedown pagedown pagedown pagedown pagedown pagedown");
    draw(cx);
    grow(cx);
    assert_eq!(bottom(cx), Some(true), "back at the end, it follows again");
}

#[gpui_kit::test]
fn home_and_end_belong_to_the_message_while_it_has_focus(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    long_chat(&app, 200, cx);
    app.update_in(cx, |app, window, cx| {
        app.composer.update(cx, |field, cx| field.focus(window, cx))
    });
    cx.simulate_keystrokes("a b home c");
    assert_eq!(draft(&app, cx), "cab");
    let transcript = bounds("transcript", cx);
    cx.simulate_click(transcript.origin + point(px(4.), px(4.)), Modifiers::default());
    cx.simulate_keystrokes("home");
    draw(cx);
    assert!(cx.debug_bounds("message-0").is_some(), "Home shows the first message");
    cx.simulate_keystrokes("end");
    draw(cx);
    assert!(cx.debug_bounds("message-199").is_some(), "End shows the last one");
}

#[gpui_kit::test]
fn keys_still_scroll_after_a_pressed_answer_scrolls_away(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    long_chat(&app, 200, cx);
    let answer = bounds("message-199", cx);
    // On the answer's text, under the space over it.
    cx.simulate_click(answer.origin + point(px(60.), px(24. + 11.)), Modifiers::default());
    for _ in 0..3 {
        cx.simulate_keystrokes("pageup");
        draw(cx);
    }
    assert!(cx.debug_bounds("message-199").is_none(), "the answer is out of sight");
    cx.simulate_keystrokes("home");
    draw(cx);
    assert!(cx.debug_bounds("message-0").is_some());
}

#[gpui_kit::test]
fn a_refused_paste_says_so_until_the_text_changes(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    let read = |read, cx: &mut VisualTestContext| {
        cx.update(|window, cx| app.update(cx, |app, cx| app.pasted(read, window, cx)));
        draw(cx);
    };
    read(Err(ClipboardReadError::Denied("NotAllowedError".into())), cx);
    assert!(cx.debug_bounds("paste-note").is_some(), "the refusal shows");
    assert_eq!(draft(&app, cx), "");

    read(Ok(Some(ClipboardItem::new_string("two\nlines".into()))), cx);
    assert_eq!(draft(&app, cx), "two\nlines");
    assert!(cx.debug_bounds("paste-note").is_none(), "it goes with the next change");
}

#[gpui_kit::test]
fn a_refused_paste_stays_with_its_chat(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    open_chat(&app, "preview-1", cx);
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.pasted(Err(ClipboardReadError::Unavailable), window, cx)
        });
    });
    open_chat(&app, "preview-2", cx);
    assert!(cx.debug_bounds("paste-note").is_none());
}

#[gpui_kit::test]
fn the_first_frame_of_a_chat_already_leaves_room_for_the_composer(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.dock.room()),
        px(crate::chat::RESTING_DOCK)
    );
    open_chat(&app, "preview-1", cx);
    let measured = app.read_with(cx, |app, _| app.dock.room());
    assert_eq!(
        measured,
        px(crate::chat::RESTING_DOCK),
        "the dock at rest is as tall as the first frame takes it for"
    );
}
