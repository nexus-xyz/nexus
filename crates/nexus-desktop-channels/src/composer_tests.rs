//! Real key events on the Board textarea, without starting a feed or making a request.
use super::{Account, Board, Channels, Destination, Session, init_test_window, mentions};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
use std::rc::Rc;

struct Offline;
impl Account for Offline {
    fn current(&self) -> bool {
        false
    }
}

fn window(cx: &mut TestAppContext) -> (Entity<Channels>, &mut VisualTestContext) {
    init_test_window(cx);
    let (view, cx) = cx.add_window_view(|w, cx| Channels::new(None, w, cx));
    cx.simulate_resize(size(px(1320.), px(840.)));
    view.update_in(cx, |v, w, cx| {
        v.session = Some(Session {
            board: Board::new("http://127.0.0.1/w/test", "fixture").unwrap(),
            account: Rc::new(Offline),
            name: "Test".into(),
            own_name: "Me".into(),
            agent: false,
            actor: "nexus:user:me".into(),
            intro_key: "test".into(),
            people: [("a".into(), "Sam A".into()), ("b".into(), "Sam B".into())].into(),
            handles: [("a".into(), "sam.lee".into()), ("b".into(), "sam.rivera".into())].into(),
        });
        v.destination.path = Some("general".into());
        v.focus_current(w, cx);
        w.activate_window();
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    (view, cx)
}

#[gpui_kit::test]
fn arrow_enter_and_tab_pick_identities_and_keep_them_across_drafts(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    cx.simulate_input("Olá @sam");
    cx.simulate_keystrokes("down enter");
    cx.simulate_input("and @SAM");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    view.update_in(cx, |v, w, cx| {
        let here = v.destination.clone();
        v.select(
            Destination {
                path: Some("other".into()),
                root: None,
            },
            w,
            cx,
        );
        assert!(!v.channel_box.has_draft(cx));
        v.select(here, w, cx);
        let input = v.channel_box.input.read(cx);
        assert_eq!(input.value().as_ref(), "Olá @sam.rivera and @sam.lee ");
        assert_eq!(
            mentions::message_text(input),
            "Olá @[nexus:user:b] and @[nexus:user:a] "
        );
        assert!(v.channel_box.editor.picker.is_none());
    });
}

#[gpui_kit::test]
fn the_dm_picker_only_completes_people_in_the_room(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    view.update(cx, |v, cx| {
        let path = "dm/private".to_string();
        v.directory.include(nexus_board_client::DirectMessage {
            path: path.clone(),
            members: vec!["me".into(), "b".into()],
            synced: false,
            note: None,
        });
        v.destination.path = Some(path);
        cx.notify();
    });
    cx.simulate_input("@sam");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, cx| {
        let input = v.channel_box.input.read(cx);
        assert_eq!(input.value().as_ref(), "@sam.rivera ");
        assert_eq!(mentions::message_text(input), "@[nexus:user:b] ");
    });
}

#[gpui_kit::test]
fn two_people_with_the_same_handle_are_distinct_picks(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    view.update(cx, |v, _| {
        v.session
            .as_mut()
            .unwrap()
            .handles
            .insert("a".into(), "sam.rivera".into());
    });
    cx.simulate_input("@sam");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("@sam");
    cx.simulate_keystrokes("down enter");
    view.read_with(cx, |v, cx| {
        let input = v.channel_box.input.read(cx);
        assert_eq!(input.value().as_ref(), "@sam.rivera @sam.rivera ");
        assert_eq!(mentions::message_text(input), "@[nexus:user:a] @[nexus:user:b] ");
    });
}

#[gpui_kit::test]
fn editing_preserves_known_and_unknown_mentions_and_leaves_code_alone(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    view.update_in(cx, |v, w, cx| {
        let original = "Olá @[nexus:user:b], @[nexus:user:a], @[nexus:user:unknown] and `@[nexus:user:b]`";
        let content = v.editable(original);
        assert_eq!(content.tokens().len(), 2);
        v.channel_box.input.update(cx, |input, cx| {
            input.set_value(content, w, cx);
            assert_eq!(mentions::message_text(input), original);
        });
    });
}

#[gpui_kit::test]
fn escape_and_shift_enter_leave_handles_as_plain_text(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    cx.simulate_input("@sam");
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, cx| {
        assert!(v.channel_box.editor.picker.is_none());
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "@sam");
    });
    cx.simulate_input(" @sam");
    cx.simulate_keystrokes("shift-enter");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let input = v.channel_box.input.read(cx);
        assert_eq!(input.value().as_ref(), "@sam @sam\n");
        assert!(input.tokens().is_empty());
        assert!(v.channel_box.editor.picker.is_none());
    });
}

#[cfg(feature = "native")]
#[gpui_kit::test]
fn replace_and_append_are_undoable_and_do_not_post_or_change_the_attachment(cx: &mut TestAppContext) {
    let (board, cx) = window(cx);
    let draft = "Olá @[nexus:user:b]";
    board.update_in(cx, |view, w, cx| {
        let original = view.editable(draft);
        view.channel_box
            .input
            .update(cx, |field, cx| field.set_value(original, w, cx));
        view.channel_box
            .editor
            .draft
            .files
            .push(nexus_board_client::Attachment {
                id: "file".into(),
                name: "draft.txt".into(),
                content_type: "text/plain".into(),
                size: 3,
            });
    });
    for replace in [true, false] {
        board.update_in(cx, |view, w, cx| {
            view.nexus.open = true;
            view.insert_answer("Suggestion", replace, w, cx);
            let current = mentions::message_text(view.channel_box.input.read(cx));
            if replace {
                assert_eq!(current, "Suggestion");
            } else {
                assert_eq!(current, format!("{draft}\n\nSuggestion"));
            }
            assert!(!view.nexus.open);
            assert_eq!(view.channel_box.editor.draft.files[0].id, "file");
            assert!(view.writing.is_none() && view.local_posts(super::Pane::Channel).is_empty());
        });
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
        cx.run_until_parked();
        board.read_with(cx, |view, cx| {
            assert_eq!(mentions::message_text(view.channel_box.input.read(cx)), draft);
            assert_eq!(view.channel_box.editor.draft.files[0].id, "file");
        });
    }
}
