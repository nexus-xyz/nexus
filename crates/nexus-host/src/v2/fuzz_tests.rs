//! Broken frames ([`nexus_protocol::fuzz`]) on this host's real socket code: each call gets one answer, any other frame
//! an error or a close, and the host goes on.

use std::time::Duration;

use nexus_protocol::conformance::{AsyncTarget, Received};
use nexus_protocol::fuzz::{Frames, Sent};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests;

/// The number of the `ping` after each frame: no frame has it.
const PROBE: u64 = 9_000_000;
/// Frames on one host. Its sessions change with each, so a new host starts over.
const FRAMES: usize = 150;
const SESSIONS: [&str; 2] = ["t_1", "t_2"];

async fn hello(host: &mut Host) {
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = watch_tests::frame(host).await;
    assert!(hello["hello"].is_object(), "{hello}");
}

/// How often the clock may move while an answer is not there, and how far each time. The host looks again after a
/// moment whether a running agent took a change or ended, for two seconds at most.
const MOMENTS: (usize, Duration) = (110, Duration::from_millis(20));

/// Everything the client hears until the host closed, or answered the probe and the call.
async fn heard(host: &mut Host, call: Option<u64>) -> Vec<Received> {
    let mut heard = Vec::new();
    let mut waits = vec![PROBE];
    waits.extend(call);
    let mut moments = MOMENTS.0;
    while !waits.is_empty() {
        let next = host.receive().await;
        match &next {
            Received::Frame(frame) if frame.get("event").is_none() => {
                waits.retain(|id| frame.get("id").and_then(Value::as_u64) != Some(*id));
            }
            Received::Frame(_) => {}
            Received::Quiet if moments > 0 => {
                moments -= 1;
                tokio::time::advance(MOMENTS.1).await;
                continue;
            }
            Received::Closed(_) | Received::Quiet => waits.clear(),
        }
        heard.push(next);
    }
    heard
}

#[test]
fn broken_frames_break_nothing() {
    let mut broken = Vec::new();
    for seed in 0..8 {
        on_a_still_clock(async {
            let mut host = watch_tests::host(&SESSIONS, json!({})).await;
            let frames = Frames::new(seed, &SESSIONS).expect("the scenarios");
            for (index, sent) in frames.take(FRAMES).enumerate() {
                host.send_raw(match &sent {
                    Sent::Text(text) => Message::text(text.clone()),
                    Sent::Binary(bytes) => Message::binary(bytes.clone()),
                })
                .await;
                host.send(json!({"id": PROBE, "call": "ping"})).await;
                let heard = heard(&mut host, sent.call()).await;
                if let Err(error) = sent.judge(&heard, PROBE) {
                    let sent = format!("{sent:?}");
                    broken.push(format!("seed {seed}, frame {index}: {error:.600}\n{sent:.600}"));
                    return;
                }
                if heard.iter().any(|received| matches!(received, Received::Closed(_))) {
                    hello(&mut host).await;
                }
            }
        });
    }
    assert!(broken.is_empty(), "{}", broken.join("\n\n"));
}
