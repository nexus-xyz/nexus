use super::*;

fn labels() -> Vec<String> {
    vec!["A".into(), "B".into()]
}

fn candidate(agent: SessionAgent) -> Candidate {
    Candidate {
        agent,
        vendor: vendor_of(agent, None),
    }
}

#[test]
fn a_vendor_that_wrote_an_attempt_never_judges() {
    let attempts = [Vendor::Anthropic, Vendor::OpenAi];
    let all = [
        candidate(SessionAgent::Claude),
        candidate(SessionAgent::Codex),
        candidate(SessionAgent::Antigravity),
    ];
    assert_eq!(
        pick_judge(&attempts, &all).map(|c| c.agent),
        Ok(SessionAgent::Antigravity)
    );
    assert_eq!(pick_judge(&attempts, &all[..2]), Err(Refusal::NoOtherVendor));
    assert_eq!(pick_judge(&attempts, &[]), Err(Refusal::NoOtherVendor));
}

#[test]
fn an_attempt_of_unknown_vendor_blocks_every_judge() {
    let all = [candidate(SessionAgent::Antigravity)];
    assert_eq!(
        pick_judge(&[Vendor::Anthropic, Vendor::Unknown], &all),
        Err(Refusal::UnknownAttemptVendor)
    );
    // A judge whose own vendor is unknown cannot prove independence either.
    let unknown = Candidate {
        agent: SessionAgent::Nexus,
        vendor: Vendor::Unknown,
    };
    assert_eq!(
        pick_judge(&[Vendor::Anthropic, Vendor::OpenAi], &[unknown]),
        Err(Refusal::NoOtherVendor)
    );
    assert_eq!(pick_judge(&[Vendor::Anthropic], &all), Err(Refusal::TooFewAttempts));
}

#[test]
fn the_nexus_agent_has_the_vendor_of_its_model() {
    let nexus = |model| vendor_of(SessionAgent::Nexus, model);
    assert_eq!(nexus(Some("anthropic/claude-sonnet-5-5")), Vendor::Anthropic);
    assert_eq!(nexus(Some("gpt-5")), Vendor::OpenAi);
    assert_eq!(nexus(Some("o3-mini")), Vendor::OpenAi);
    assert_eq!(nexus(Some("gemini-2.5-pro")), Vendor::Google);
    // `opus` starts with an o, and is no o-series model.
    assert_eq!(nexus(Some("opus-thing")), Vendor::Unknown);
    assert_eq!(nexus(None), Vendor::Unknown);
}

#[test]
fn a_reply_is_one_object_bare_or_in_one_fence() {
    let bare = r#"{"recommended": "B", "reason": "Smaller diff."}"#;
    let expected = Ok(Pick {
        label: "B".into(),
        reason: "Smaller diff.".into(),
    });
    assert_eq!(parse_reply(bare, &labels()), expected);
    assert_eq!(parse_reply(&format!("```json\n{bare}\n```"), &labels()), expected);
    assert_eq!(parse_reply(&format!("  ```\n{bare}\n```\n"), &labels()), expected);
    assert_eq!(parse_reply(&format!("```JSON\n{bare}\n```"), &labels()), expected);
}

#[test]
fn a_reply_with_anything_else_is_refused() {
    let object = r#"{"recommended": "A", "reason": "ok"}"#;
    let refused = |text: &str| parse_reply(text, &labels());
    assert_eq!(
        refused(&format!("Here it is:\n```json\n{object}\n```")),
        Err(ReplyError::NotOneObject)
    );
    assert_eq!(
        refused(&format!("```json\n{object}\n```\nDone.")),
        Err(ReplyError::NotOneObject)
    );
    assert_eq!(
        refused(&format!("```json\n{object}\n{object}\n```")),
        Err(ReplyError::NotJson)
    );
    assert_eq!(refused(&format!("{object}\n{object}")), Err(ReplyError::NotJson));
    assert_eq!(refused(&format!("```json\n{object}")), Err(ReplyError::NotOneObject));
    assert_eq!(
        refused(&format!("```python\n{object}\n```")),
        Err(ReplyError::NotOneObject)
    );
    assert_eq!(
        refused(&format!("```\n{object}\n``` ```\n{object}\n```")),
        Err(ReplyError::NotOneObject)
    );
    assert_eq!(refused("not json"), Err(ReplyError::NotJson));
    assert_eq!(
        refused(r#"{"recommended": "A", "reason": "ok", "extra": 1}"#),
        Err(ReplyError::NotJson)
    );
    assert_eq!(
        refused(r#"{"recommended": "C", "reason": "ok"}"#),
        Err(ReplyError::UnknownLabel)
    );
    assert_eq!(
        refused(r#"{"recommended": "a", "reason": "ok"}"#),
        Err(ReplyError::UnknownLabel)
    );
    assert_eq!(
        refused(r#"{"recommended": "A", "reason": "  \n "}"#),
        Err(ReplyError::EmptyReason)
    );
}

#[test]
fn a_long_or_multiline_reason_becomes_one_short_line() {
    let long = "word ".repeat(100);
    let reply = format!(r#"{{"recommended": "A", "reason": "first\nsecond {long}"}}"#);
    let pick = parse_reply(&reply, &labels()).expect("a pick");
    assert!(!pick.reason.contains('\n'));
    assert!(pick.reason.starts_with("first second"));
    assert_eq!(pick.reason.chars().count(), MAX_REASON + 1);
    assert!(pick.reason.ends_with('\u{2026}'));
}

#[test]
fn a_recommendation_is_fresh_only_while_every_head_is_the_one_read() {
    let heads = |list: &[(&str, &str)]| -> BTreeMap<String, String> {
        list.iter()
            .map(|(id, head)| (id.to_string(), head.to_string()))
            .collect()
    };
    let recommendation = Recommendation {
        evaluated: heads(&[("a", "1"), ("b", "2")]),
        attempt: "a".into(),
        pick: JudgePick {
            reason: "ok".into(),
            judge: "Codex".into(),
        },
    };
    assert!(recommendation.is_fresh(&heads(&[("a", "1"), ("b", "2")])));
    // The chosen attempt moved, a sibling moved, an attempt left, an attempt joined.
    assert!(!recommendation.is_fresh(&heads(&[("a", "9"), ("b", "2")])));
    assert!(!recommendation.is_fresh(&heads(&[("a", "1"), ("b", "9")])));
    assert!(!recommendation.is_fresh(&heads(&[("a", "1")])));
    assert!(!recommendation.is_fresh(&heads(&[("a", "1"), ("b", "2"), ("c", "3")])));
}

#[test]
fn the_prompt_gives_each_attempt_an_equal_share_and_names_the_verdict() {
    let entry = |label: &str, diff: &str| Entry {
        label: label.into(),
        summary: Some("Fixed it".into()),
        verdict: CheckWord::Failed,
        diff: diff.into(),
    };
    let big = "x".repeat(DIFF_BUDGET);
    let text = prompt("Fix the bug", &[entry("A", &big), entry("B", "small")]);
    assert!(text.contains("Check: Failed"));
    assert!(text.contains("Diff (cut):"));
    assert!(text.contains("Diff:\nsmall"));
    assert!(text.contains("\"A\", \"B\""));
    assert!(text.chars().count() < DIFF_BUDGET + 2_000);
    assert_eq!(label(0), "A");
    assert_eq!(label(2), "C");
}
