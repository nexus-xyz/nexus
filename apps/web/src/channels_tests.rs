//! Channels in the app's window: when they are offered, their address, and the way in and out. Their screens have their
//! own tests (`nexus-desktop-channels`), and the browser cases talk to a Board (`qa/cases/9-channels.mjs`).

use gpui_kit::Modifiers;
use nexus_board_client::Shared;

use super::*;
use crate::channels::ChannelsOpen;
use crate::images::{Files, Offered};

const BOARD: &str = "http://127.0.0.1:9/app/api/board/ten_acme";

/// The page names a Board at `url`. Its token never comes, so nothing is asked of it here.
fn serve(app: &Entity<NexusWeb>, url: &str, cx: &mut VisualTestContext) {
    app.update(cx, |app, _| {
        let ask = Shared::new(|_| std::future::pending().boxed());
        app.channels = ChannelsOpen::served_by(url.into(), ask);
    });
}

/// Gateway says who `token` is: a person of organization `tenant`.
fn known(app: &Entity<NexusWeb>, tenant: &str, kind: &str, cx: &mut VisualTestContext) {
    let account = json!({
        "user": {"id": "usr_ada", "name": "Ada Lovelace", "email": "ada@example.com"},
        "tenant": {"id": tenant, "name": "Acme", "kind": kind},
    });
    let account = serde_json::from_value(account).expect("an account");
    app.update(cx, |app, cx| app.set_account("t", account, cx));
    draw(cx);
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn address(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> String {
    app.read_with(cx, |app, _| app.route_path().expect("an address"))
}

fn on_board(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> bool {
    app.read_with(cx, |app, _| app.channels.active())
}

#[gpui_kit::test]
fn the_board_row_shows_only_for_the_organization_the_board_is_of(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    known(&app, "ten_acme", "company", cx);
    assert!(!drawn("channels", cx), "the page names no Board");
    serve(&app, BOARD, cx);
    known(&app, "ten_other", "company", cx);
    assert!(!drawn("channels", cx), "another organization's Board gets no token");
    known(&app, "ten_acme", "personal", cx);
    assert!(!drawn("channels", cx), "a person alone has no channels");
    known(&app, "ten_acme", "company", cx);
    assert!(drawn("channels", cx) && drawn("board-new-group", cx));
}

#[gpui_kit::test]
fn channels_open_over_the_chat_and_give_it_back(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    serve(&app, BOARD, cx);
    known(&app, "ten_acme", "company", cx);
    click("channels", cx);
    assert!(on_board(&app, cx));
    assert_eq!(address(&app, cx), "/acme/board");
    assert!(!drawn("composer-surface", cx), "the chat is behind");

    // Their own keys come first: Escape goes back to the chat, which kept its place.
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!on_board(&app, cx));
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
    assert_eq!(shown(&app, cx), ["What is new?", "Not much."]);

    // The open chat's own row leaves them too.
    click("channels", cx);
    app.update(cx, |app, cx| app.open_chat("cs_1".into(), cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/sessions/cs_1");
    assert!(drawn("composer-surface", cx));
}

#[gpui_kit::test]
fn an_address_of_channels_opens_them_once_the_person_is_known(cx: &mut TestAppContext) {
    let board = || Route {
        org: Some("acme".into()),
        board: true,
        ..Route::default()
    };
    let (app, _server, _, cx) = signed_in(None, cx);
    serve(&app, BOARD, cx);
    app.update(cx, |app, cx| app.show(board(), cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme/board", "the address waits with them");
    assert!(!drawn("composer-surface", cx), "no new chat meanwhile");
    known(&app, "ten_acme", "company", cx);
    assert!(on_board(&app, cx) && drawn("channels", cx));

    // Back in the history: the new chat before them.
    app.update(cx, |app, cx| {
        let home = Route {
            board: false,
            ..board()
        };
        app.show(home, cx)
    });
    draw(cx);
    assert!(!on_board(&app, cx) && drawn("composer-surface", cx));

    // An organization without Channels goes to a new chat.
    app.update(cx, |app, _| app.channels = ChannelsOpen::default());
    app.update(cx, |app, cx| app.show(board(), cx));
    draw(cx);
    assert_eq!(address(&app, cx), "/acme");
}

#[gpui_kit::test]
fn signing_out_ends_the_boards_sign_in(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(None, cx);
    serve(&app, BOARD, cx);
    known(&app, "ten_acme", "company", cx);
    click("channels", cx);
    app.update(cx, |app, cx| {
        app.asked(Err(Failure::SignedOut), &Route::default(), cx);
        assert!(!app.channels.active());
    });
    draw(cx);
    assert!(!drawn("channels", cx));
}

#[gpui_kit::test]
fn a_file_dropped_on_a_channel_does_not_go_to_the_chat_behind(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    serve(&app, BOARD, cx);
    known(&app, "ten_acme", "company", cx);
    let drop_one = |cx: &mut VisualTestContext| {
        let file = Offered {
            name: "notes.txt".into(),
            media_type: "text/plain".into(),
            size: 5,
            bytes: futures::future::ready(Ok(b"Notes".to_vec())).boxed_local(),
        };
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.on_files(Files::Dragged(true), window, cx);
                assert_eq!(app.files_over, !app.channels.active(), "the chat says what a drop does");
                app.on_files(Files::Given(vec![file]), window, cx);
            })
        });
        draw(cx);
        app.read_with(cx, |app, _| app.drafts.images(&app.open().id).all().count())
    };
    click("channels", cx);
    assert_eq!(drop_one(cx), 0);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(drop_one(cx), 1, "with the chat on screen it takes the file");
}

#[gpui_kit::test]
fn the_search_opens_over_channels_and_closes_back_to_them(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    serve(&app, BOARD, cx);
    known(&app, "ten_acme", "company", cx);
    click("channels", cx);
    click("search-button", cx);
    assert!(drawn("search", cx));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(
        !drawn("search", cx) && on_board(&app, cx),
        "Escape closes the search alone"
    );
    cx.simulate_input("lost");
    let words = app.read_with(cx, |app, cx| app.composer.read(cx).value().to_string());
    assert_eq!(words, "", "no typing goes to the chat behind");
    // A session from the search leaves Channels.
    click("search-button", cx);
    cx.simulate_input("lisbon");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert!(!on_board(&app, cx));
    assert_eq!(address(&app, cx), "/acme/sessions/cs_2");
}
