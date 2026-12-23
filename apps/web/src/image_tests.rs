//! Images in a chat's message, from the paste to the server.

use super::*;
use crate::images::Offered;

const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn paste(app: &Entity<NexusWeb>, bytes: Vec<u8>, cx: &mut VisualTestContext) {
    let offered = Offered {
        name: "Pasted image.png".into(),
        media_type: "image/png".into(),
        bytes: futures::future::ready(Ok(bytes)).boxed_local(),
    };
    cx.update(|window, cx| app.update(cx, |app, cx| app.attach(vec![offered], false, window, cx)));
}

fn dot() -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(DOT).expect("base64")
}

fn attached(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> usize {
    app.read_with(cx, |app, _| app.drafts.images(&app.open().id).len())
}

#[gpui_kit::test]
fn a_message_goes_after_its_image_and_before_the_next_one(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    paste(&app, dot(), cx);
    // Enter comes before the image is ready.
    cx.simulate_input("What is this?");
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!((draft(&app, cx).as_str(), attached(&app, cx)), ("", 0));
    cx.simulate_input("And then?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    let changes = |frame: &&Value| frame["args"]["idempotencyKey"].is_string();
    let sent: Vec<&str> = server
        .heard
        .iter()
        .filter(changes)
        .filter_map(|frame| frame["call"].as_str())
        .collect();
    assert_eq!(sent, ["uploadAttachment", "sendSessionMessage", "sendSessionMessage"]);
    let upload = &server.calls("uploadAttachment")[0];
    assert_eq!((&upload["session"], &upload["done"]), (&json!("cs_1"), &json!(true)));
    let messages = server.calls("sendSessionMessage");
    assert_eq!(messages[0]["text"], "What is this?");
    assert_eq!(messages[0]["attachments"].as_array().map(Vec::len), Some(1));
    assert_eq!(messages[1]["text"], "And then?");
}

#[gpui_kit::test]
fn an_image_that_did_not_go_up_comes_back_with_its_words(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    server.refuses = Some(("uploadAttachment", "server_error"));
    paste(&app, dot(), cx);
    draw(cx);
    cx.simulate_input("What is this?");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    assert_eq!(draft(&app, cx), "What is this?");
    assert_eq!(attached(&app, cx), 1);
    assert_eq!(error(&app, cx).as_deref(), Some("Refused."));
}

#[gpui_kit::test]
fn a_question_with_an_image_is_asked_again_with_it(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    let fail = |server: &mut Server, turn: &str, cx: &mut VisualTestContext| {
        server.emit(json!({"kind": "notice", "text": "Attached: Pasted image.png"}), cx);
        server.emit(end(turn, "error", Some("The model is busy")), cx);
    };
    paste(&app, dot(), cx);
    draw(cx);
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    fail(&mut server, "tu_100", cx);
    let last = app.read_with(cx, |app, _| app.open().messages.last().map(crate::lines::Line::words));
    assert_eq!(last.as_deref(), Some("Attached: Pasted image.png"));
    app.update(cx, |app, cx| app.try_again(cx));
    server.settle(cx);
    assert_eq!(server.calls("uploadAttachment").len(), 2);
    // Sent by another page: this one has no image to send again.
    server.emit(end("tu_101", "completed", None), cx);
    server.emit(json!({"kind": "user", "text": "Another one"}), cx);
    server.emit(json!({"kind": "turnStart", "turnId": "tu_9"}), cx);
    fail(&mut server, "tu_9", cx);
    app.read_with(cx, |app, _| assert!(!app.open().again));
}

#[gpui_kit::test]
fn a_paste_says_why_it_takes_no_image(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let note = |cx: &mut VisualTestContext| {
        draw(cx);
        app.read_with(cx, |app, _| app.paste_note.as_ref().map(|note| note.to_string()))
    };
    for _ in 0..8 {
        paste(&app, dot(), cx);
    }
    assert_eq!(note(cx), None);
    paste(&app, dot(), cx);
    assert_eq!(note(cx).as_deref(), Some("A message takes at most 8 images."));
    assert_eq!(attached(&app, cx), 8);
    let id = app.read_with(cx, |app, _| app.drafts.images(&app.open().id)[0].id());
    app.update(cx, |app, _| app.drafts.detach(&app.open().id.clone(), id));
    paste(&app, b"not an image".to_vec(), cx);
    assert_eq!(
        note(cx).as_deref(),
        Some("Pasted image.png is not an image Nexus can read.")
    );
    assert_eq!(attached(&app, cx), 7);
}
