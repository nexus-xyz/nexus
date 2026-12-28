//! Broken frames ([`nexus_protocol::fuzz`]) on this host's real socket code: each call gets one answer, any other frame
//! an error or a close, and the host goes on.

use std::time::{Duration, Instant};

use nexus_protocol::conformance::{AsyncTarget, Received};
use nexus_protocol::fuzz::{Frames, Sent};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

#[cfg(unix)]
use super::bare_machine::BareMachine;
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

/// How long an answer may take after that, in real time. A call can wait for a program such as `gh`, which a clock that
/// stands still does not wait for, and a busy computer runs it late.
const ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// Everything the client hears until the host closed, or answered the probe and the call. The last is
/// [`Received::Quiet`] when an answer did not come `within` this time.
async fn heard(host: &mut Host, call: Option<u64>, within: Duration) -> Vec<Received> {
    let mut heard = Vec::new();
    let mut waits = vec![PROBE];
    waits.extend(call);
    let mut moments = MOMENTS.0;
    let mut late: Option<Instant> = None;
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
            Received::Quiet if late.get_or_insert_with(Instant::now).elapsed() < within => {
                // The clock goes at its real pace now, so what the host waits for with a limit can still end.
                nexus_task::spawn_blocking(|| std::thread::sleep(MOMENTS.1))
                    .await
                    .expect("a moment");
                tokio::time::advance(MOMENTS.1).await;
                continue;
            }
            Received::Closed(_) | Received::Quiet => waits.clear(),
        }
        heard.push(next);
    }
    heard
}

/// Whether `sent` can reach the `gh` of the computer: only Unix tests have one of their own (`bare_machine.rs`).
fn runs_gh(sent: &Sent) -> bool {
    let calls = ["getPullRequest", "changePullRequest", "mergePullRequest"];
    matches!(sent, Sent::Text(text) if calls.iter().any(|call| text.contains(call)))
}

#[test]
fn broken_frames_break_nothing() {
    let mut broken = Vec::new();
    for seed in 0..8 {
        if !broken.is_empty() {
            // Each missing answer takes the whole wait.
            break;
        }
        on_a_still_clock(async {
            let mut host = watch_tests::host(&SESSIONS, json!({})).await;
            let frames = Frames::new(seed, &SESSIONS).expect("the scenarios");
            for (index, sent) in frames.take(FRAMES).enumerate() {
                if cfg!(windows) && runs_gh(&sent) {
                    continue;
                }
                host.send_raw(match &sent {
                    Sent::Text(text) => Message::text(text.clone()),
                    Sent::Binary(bytes) => Message::binary(bytes.clone()),
                })
                .await;
                host.send(json!({"id": PROBE, "call": "ping"})).await;
                let heard = heard(&mut host, sent.call(), ANSWERS_WITHIN).await;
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

/// The programs that a call waits for take real time, however fast the test's clock goes.
#[cfg(unix)]
#[test]
fn an_answer_that_waits_for_a_program_is_heard() {
    on_a_still_clock(async {
        let mut host = watch_tests::host(&SESSIONS, json!({})).await;
        let gh = host.folder().parent().expect("a home").join(BareMachine::GH);
        std::fs::remove_file(&gh).expect("removed");
        nexus_workbench::process::write_fake_script(&gh, "#!/bin/sh\nsleep 1\nexit 1\n");
        let change = json!({"kind": "attach", "urls": ["https://github.com/owner/name/pull/1"]});
        let args = json!({"session": "t_1", "change": change, "idempotencyKey": "k"});
        let linked = watch_tests::call(&mut host, "changeSessionPullRequests", args).await;
        assert!(linked["ok"].is_object(), "{linked}");
        host.send(json!({"id": 2, "call": "getPullRequest", "args": {"session": "t_1"}}))
            .await;
        host.send(json!({"id": PROBE, "call": "ping"})).await;
        let answers = heard(&mut host, Some(2), ANSWERS_WITHIN).await;
        assert!(
            matches!(answers.last(), Some(Received::Frame(frame)) if frame["error"]["code"] == "code_host_failed"),
            "{answers:?}"
        );
    });
}

#[test]
fn an_answer_that_never_comes_ends_the_wait() {
    on_a_still_clock(async {
        let mut host = watch_tests::host(&SESSIONS, json!({})).await;
        host.send(json!({"id": PROBE, "call": "ping"})).await;
        let heard = heard(&mut host, Some(2), Duration::from_millis(100)).await;
        assert!(matches!(heard.last(), Some(Received::Quiet)), "{heard:?}");
    });
}
