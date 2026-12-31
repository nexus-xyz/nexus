use super::*;

fn waits(request_id: &str) -> WbEvent {
    NoticeKind::SignInWait {
        request_id: request_id.into(),
        agent: SessionAgent::Codex,
    }
    .notice("Sign in to ChatGPT to start this session.")
}

fn left(events: &[WbEvent]) -> Option<(String, i64)> {
    open_in((1..).zip(events)).map(|open| (open.request_id, open.seq))
}

#[test]
fn a_prompt_is_open_until_its_own_end() {
    assert_eq!(left(&[]), None);
    assert_eq!(left(&[waits("a")]), Some(("a".into(), 1)));
    for signed_in in [true, false] {
        assert_eq!(left(&[waits("a"), closed("a".into(), signed_in)]), None);
        assert_eq!(
            left(&[waits("a"), closed("b".into(), signed_in)]),
            Some(("a".into(), 1))
        );
    }
    assert_eq!(
        left(&[waits("a"), closed("a".into(), false), waits("b")]),
        Some(("b".into(), 3))
    );
}

/// What leaves the machine says which agent waits, and nothing of the person's.
#[test]
fn the_event_holds_an_id_and_an_agent() {
    assert_eq!(
        serde_json::to_value(waits("signin_turn_1")).expect("json"),
        serde_json::json!({
            "kind": "notice",
            "text": "Sign in to ChatGPT to start this session.",
            "noticeKind": { "type": "signInWait", "requestId": "signin_turn_1", "agent": "codex" },
        })
    );
}
