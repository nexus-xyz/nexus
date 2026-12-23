//! Images and data files in a chat's message, from the paste, the drop or the picker to the server.

use super::*;
use crate::images::{Files, Offered};

const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn offered(name: &str, media_type: &str, bytes: Vec<u8>) -> Offered {
    Offered {
        name: name.into(),
        media_type: media_type.into(),
        size: bytes.len(),
        bytes: futures::future::ready(Ok(bytes)).boxed_local(),
    }
}

fn paste(app: &Entity<NexusWeb>, bytes: Vec<u8>, cx: &mut VisualTestContext) {
    let offered = offered("Pasted image.png", "image/png", bytes);
    cx.update(|window, cx| app.update(cx, |app, cx| app.attach(vec![offered], false, window, cx)));
}

/// The person drags files over the page, drops them, or picks them.
fn files(app: &Entity<NexusWeb>, files: Files, cx: &mut VisualTestContext) {
    cx.update(|window, cx| app.update(cx, |app, cx| app.on_files(files, window, cx)));
    draw(cx);
}

fn note(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, _| app.paste_note.as_ref().map(|note| note.to_string()))
}

fn dot() -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(DOT).expect("base64")
}

fn attached(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> usize {
    app.read_with(cx, |app, _| app.drafts.images(&app.open().id).all().count())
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
    let id = app.read_with(cx, |app, _| app.drafts.images(&app.open().id).images[0].id);
    app.update(cx, |app, _| app.drafts.detach(&app.open().id.clone(), id));
    paste(&app, b"not an image".to_vec(), cx);
    assert_eq!(
        note(cx).as_deref(),
        Some("Pasted image.png is not an image Nexus can read.")
    );
    assert_eq!(attached(&app, cx), 7);
}

#[gpui_kit::test]
fn dropped_files_go_up_with_the_message(cx: &mut TestAppContext) {
    let (app, mut server, _, cx) = signed_in(Some("cs_1"), cx);
    files(&app, Files::Dragged(true), cx);
    assert!(app.read_with(cx, |app, _| app.files_over));
    // Windows says a CSV is Excel's. Its name decides.
    let csv = offered("sales.csv", "application/vnd.ms-excel", b"a,b\n1,2".to_vec());
    files(
        &app,
        Files::Given(vec![csv, offered("dot.png", "image/png", dot())]),
        cx,
    );
    assert!(!app.read_with(cx, |app, _| app.files_over));
    assert_eq!((attached(&app, cx), note(&app, cx)), (2, None));
    // The caret is in the composer.
    cx.simulate_input("Sum it");
    cx.simulate_keystrokes("enter");
    server.settle(cx);
    let uploads = server.calls("uploadAttachment");
    let sent = |at: usize| (uploads[at]["name"].as_str(), uploads[at]["mediaType"].as_str());
    // Images first, as their cards show.
    assert_eq!(sent(0), (Some("dot.png"), Some("image/png")));
    assert_eq!(sent(1), (Some("sales.csv"), Some("text/csv")));
    let message = &server.calls("sendSessionMessage")[0];
    assert_eq!(message["text"], "Sum it");
    assert_eq!(message["attachments"].as_array().map(Vec::len), Some(2));
}

#[gpui_kit::test]
fn a_chat_says_which_files_it_leaves_out(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let give = |given: Vec<Offered>, cx: &mut VisualTestContext| {
        files(&app, Files::Given(given), cx);
        (attached(&app, cx), note(&app, cx).unwrap_or_default())
    };
    let text = |name: &str| offered(name, "text/plain", b"words".to_vec());
    // The one it takes still goes in.
    let (count, why) = give(vec![text("a.txt"), offered("a.pdf", "application/pdf", vec![1])], cx);
    assert_eq!(
        (count, why.as_str()),
        (1, "A chat takes images and data files (CSV, JSON, text and Excel).")
    );
    // It does not read a file it will not take.
    let mut large = text("large.csv");
    large.size = 6 * 1024 * 1024;
    large.bytes = futures::future::pending().boxed_local();
    let (count, why) = give(vec![large], cx);
    assert_eq!(
        (count, why.as_str()),
        (1, "large.csv is too large: a file may be at most 5 MB.")
    );
    let (count, why) = give((0..8).map(|at| text(&format!("{at}.txt"))).collect(), cx);
    assert_eq!((count, why.as_str()), (8, "A message takes at most 8 files."));
    // Images have a count of their own.
    assert_eq!(
        give(vec![offered("dot.png", "image/png", dot())], cx),
        (9, String::new())
    );
}
