use futures::{SinkExt as _, StreamExt as _};
use serde_json::json;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

use super::*;
use crate::calendar::untitled_create;
use crate::fake::FakeGateway;

/// A speech service on a local port: each socket says one finished turn, then ends its session.
async fn speech_service() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a local port");
    let address = format!("ws://{}", listener.local_addr().expect("its address"));
    tokio::spawn(async move {
        let mut order = 0;
        while let Ok((stream, _)) = listener.accept().await {
            let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
                continue;
            };
            let turn = json!({
                "type": "Turn", "turn_order": 0, "end_of_turn": true, "turn_is_formatted": true,
                "transcript": format!("Session {order}."), "speaker_label": "A",
                "words": [ { "text": "Session", "start": 0, "end": 500 } ],
            });
            order += 1;
            socket.send(Message::Text(turn.to_string().into())).await.ok();
            socket
                .send(Message::Text(json!({ "type": "Termination" }).to_string().into()))
                .await
                .ok();
        }
    });
    address
}

async fn recording_meeting(fake: &FakeGateway) -> String {
    fake.create(untitled_create("Daily")).await.expect("created").meeting.id
}

#[test]
fn microphone_problems_read_as_capture_failures() {
    assert_eq!(mic_failure(Problem::Denied), Failure::MicRefused);
    assert_eq!(mic_failure(Problem::NoMicrophone), Failure::NoMicrophone);
    assert_eq!(mic_failure(Problem::Failed), Failure::SpeechLost);
    assert_eq!(mic_failure(Problem::Unavailable), Failure::SpeechLost);
}

#[tokio::test]
async fn a_meeting_token_is_asked_per_stream_and_a_503_reads_as_unavailable() {
    let fake = FakeGateway::on();
    let id = recording_meeting(&fake).await;
    let system = token(Arc::new(fake.clone()), &id, Channel::System);
    assert_eq!(system().await, Ok("ws://speech.invalid/1".into()));
    assert_eq!(fake.tokens(), [(id.clone(), Channel::System)]);
    fake.refuse_tokens();
    assert_eq!(system().await, Err(Problem::Failed));
    assert_eq!(
        token(Arc::new(fake.clone()), "mtg_unknown", Channel::Mic)().await,
        Err(Problem::Failed)
    );
}

#[tokio::test]
async fn an_ended_session_opens_a_new_token_and_its_turns_keep_coming() {
    let fake = FakeGateway::on();
    fake.set_speech(&speech_service().await);
    let id = recording_meeting(&fake).await;
    let token = token(Arc::new(fake.clone()), &id, Channel::Mic);
    let (events_tx, mut events) = futures::channel::mpsc::unbounded();
    let (_audio_tx, mut audio) = mpsc::unbounded_channel();
    let (stop_tx, mut stop) = oneshot::channel();
    let socket = ears::connect(&token).await.expect("the first socket");
    let streaming =
        tokio::spawn(async move { speak(Channel::Mic, &token, socket, &mut audio, &mut stop, &events_tx).await });
    let mut seen = Vec::new();
    while seen.len() < 4 {
        seen.push(events.next().await.expect("an event"));
    }
    assert_eq!(seen[0], StreamEvent::Socket(Channel::Mic));
    assert!(matches!(&seen[1], StreamEvent::Message(Channel::Mic, text) if text.contains("Session 0.")));
    assert_eq!(seen[2], StreamEvent::Socket(Channel::Mic));
    assert!(matches!(&seen[3], StreamEvent::Message(Channel::Mic, text) if text.contains("Session 1.")));
    assert!(fake.tokens().len() >= 2, "one token per session");
    assert!(
        fake.tokens()
            .iter()
            .all(|(meeting, channel)| *meeting == id && *channel == Channel::Mic)
    );
    stop_tx.send(()).ok();
    assert_eq!(streaming.await.expect("the stream ends"), Streamed::Stopped);
}

#[tokio::test]
async fn a_token_refused_at_the_sessions_end_loses_the_stream() {
    let fake = FakeGateway::on();
    fake.set_speech(&speech_service().await);
    let id = recording_meeting(&fake).await;
    let token = token(Arc::new(fake.clone()), &id, Channel::System);
    let socket = ears::connect(&token).await.expect("the first socket");
    // The meeting stops recording before the session ends: no new token comes.
    fake.refuse_tokens();
    let (events_tx, _events) = futures::channel::mpsc::unbounded();
    let (_audio_tx, mut audio) = mpsc::unbounded_channel();
    let (_stop_tx, mut stop) = oneshot::channel();
    let streamed = speak(Channel::System, &token, socket, &mut audio, &mut stop, &events_tx).await;
    assert_eq!(streamed, Streamed::Lost);
}
