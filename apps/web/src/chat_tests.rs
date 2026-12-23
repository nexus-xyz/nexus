use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use nexus_desktop_ui::frost::{self, INSET};
use nexus_desktop_ui::{chat_width, tokens};
use nexus_desktop_values::chat_width::{ChatWidth, GUTTERS, Preset, STANDARD_PX};

use crate::app::{NexusWeb, OpenChat};
use crate::chat::{COPIED_FOR, RESTING_DOCK};

/// The preview in a window of 1440 x 900.
fn preview(cx: &mut TestAppContext) -> (Entity<NexusWeb>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let window = cx.add_window(|window, cx| {
        let app = cx.new(|cx| NexusWeb::new(window, cx));
        gpui_kit::base::Root::new(app, window, cx)
    });
    let app = window
        .update(cx, |root, _, _| {
            root.view().clone().downcast::<NexusWeb>().expect("the app's view")
        })
        .expect("an open window");
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.simulate_resize(size(px(1440.), px(900.)));
    app.update(cx, |app, cx| app.start_preview(cx));
    draw(cx);
    (app, cx)
}

/// Draws twice: the composer's height is known after the first frame, and the transcript leaves room for it in the next.
fn draw(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_composer_moves_from_the_middle_to_the_foot(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    let middle = cx
        .debug_bounds("composer-surface")
        .expect("an empty chat has a composer");
    assert!(
        middle.center().y > px(400.) && middle.center().y < px(560.),
        "{middle:?}"
    );

    app.update(cx, |app, cx| app.open_chat("preview-1".into(), cx));
    draw(cx);
    let foot = cx
        .debug_bounds("composer-surface")
        .expect("an open chat has a composer");
    assert_eq!(foot.bottom(), px(900. + 44. - RESTING_DOCK));
    // Desktop's chat column, not the column less its gutters.
    assert_eq!(foot.size.width, px(STANDARD_PX));
    assert_eq!(middle.size.width, px(STANDARD_PX));
}

#[gpui_kit::test]
fn a_wider_conversation_takes_the_room_beside_the_sidebar(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    app.update(cx, |app, cx| app.open_chat("preview-1".into(), cx));
    let bounds = |selector, cx: &mut VisualTestContext| cx.debug_bounds(selector).expect("drawn");
    let mut pick = |preset, window: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(window), px(900.)));
        cx.update(|_, cx| chat_width::set(ChatWidth::preset(preset), cx).expect("kept"));
        draw(cx);
        bounds("composer-surface", cx)
    };
    let beside = tokens::SIDEBAR + frost::GUTTER;
    let fit = pick(Preset::FitWindow, 1440., cx);
    assert_eq!(fit.size.width, px(1440. - beside - GUTTERS));
    // 85% of the room.
    let wide = pick(Preset::Wide, 1440., cx);
    assert!(
        (f32::from(wide.size.width) - (1440. - beside) * 0.85).abs() < 1.,
        "{wide:?}"
    );
    assert_eq!(pick(Preset::Standard, 1440., cx).size.width, px(STANDARD_PX));
    // A phone has one column with small gutters, whatever is picked.
    app.update(cx, |app, _| app.list_open = false);
    for preset in Preset::ALL {
        assert_eq!(pick(preset, 390., cx).size.width, px(390. - 32.), "{preset:?}");
    }
}

/// A chat that did not load kept no messages, and showed the new chat's question over its error.
#[test]
fn a_chat_that_failed_to_load_is_not_a_new_one() {
    let failed = OpenChat {
        id: Some("cs_1".into()),
        ..OpenChat::default()
    };
    assert!(!failed.is_empty());
    assert!(OpenChat::default().is_empty());
}

#[gpui_kit::test]
fn copy_takes_the_message_as_written_and_its_check_goes_away(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    app.update(cx, |app, cx| {
        app.open_chat("preview-2".into(), cx);
        app.copy_message(1, cx);
    });
    let copied = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert!(copied.contains("- **Chat history** is kept per machine."), "{copied}");
    assert_eq!(app.read_with(cx, |app, _| app.copied), Some(1));
    cx.executor().advance_clock(COPIED_FOR * 2);
    cx.run_until_parked();
    assert_eq!(app.read_with(cx, |app, _| app.copied), None);
}

/// The composer floats over the transcript, which takes the focus on a press between messages. It took it from a press
/// on the composer too, so typing went nowhere.
#[gpui_kit::test]
fn a_press_on_the_composer_of_an_open_chat_takes_typing(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    app.update(cx, |app, cx| app.open_chat("preview-1".into(), cx));
    draw(cx);
    let composer = cx
        .debug_bounds("composer-surface")
        .expect("an open chat has a composer");
    cx.simulate_click(composer.center(), Modifiers::default());
    cx.simulate_input("hello");
    let typed = app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string());
    assert_eq!(typed, "hello");
}

/// The composer grows with its text, and covered the end of the answer the person was reading.
#[gpui_kit::test]
fn the_end_of_the_chat_stays_in_view_as_the_composer_grows(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    cx.simulate_resize(size(px(1000.), px(420.)));
    app.update(cx, |app, cx| app.open_chat("preview-1".into(), cx));
    draw(cx);
    let short = cx
        .debug_bounds("composer-surface")
        .expect("an open chat has a composer");
    cx.simulate_click(short.center(), Modifiers::default());
    cx.simulate_input("one\ntwo\nthree\nfour\nfive");
    draw(cx);
    let tall = cx
        .debug_bounds("composer-surface")
        .expect("an open chat has a composer");
    assert!(tall.size.height > short.size.height + px(40.), "{short:?} {tall:?}");
    let (last, away) = app.read_with(cx, |app, _| (app.open().rows() - 1, app.transcript.is_away()));
    assert!(!away, "the chat is still at its end");
    let answer = cx
        .debug_bounds(["message-0", "message-1", "message-2", "message-3"][last])
        .expect("the last answer is in view");
    assert!(answer.bottom() <= tall.top(), "{answer:?} {tall:?}");
}

#[gpui_kit::test]
fn the_persons_menu_stays_inside_the_sidebar(cx: &mut TestAppContext) {
    let (app, cx) = preview(cx);
    app.update(cx, |app, cx| {
        app.shell.person_menu = true;
        cx.notify();
    });
    draw(cx);
    let menu = cx.debug_bounds("person-menu").expect("the menu is open");
    // The sidebar's card starts `INSET` in from the window's edge.
    assert!(menu.right() < px(INSET + tokens::SIDEBAR), "{menu:?}");
}
