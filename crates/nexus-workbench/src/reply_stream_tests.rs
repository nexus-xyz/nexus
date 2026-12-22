use super::*;

fn key() -> Key {
    ("m:0".into(), None)
}

/// Plays the reveal fixtures (`nexus-session-types`) through this filter in `mode`, and compares what the screen has.
fn play_fixtures(mode: ReplyStreaming) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../nexus-session-types/fixtures/reply-reveal.json"
    );
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the fixture file")).expect("JSON");
    let start = Instant::now();
    for case in fixture["cases"].as_array().expect("the cases") {
        let mut filter = ReplyFilter::default();
        let (mut text, mut screen) = (String::new(), String::new());
        for step in case["steps"].as_array().expect("the steps") {
            let now = start + Duration::from_millis(step["at"].as_u64().expect("a time"));
            if let Some(whole) = step["text"].as_str() {
                text = whole.to_owned();
            }
            if let Some(more) = step["add"].as_str() {
                text.push_str(more);
            }
            if step.get("add").is_some() || step.get("text").is_some() {
                if let Some(next) = filter.delta(mode, &key(), &text, now) {
                    // Word by word sends each text as it comes. The other modes send only what is new.
                    let new = mode == ReplyStreaming::Word || next != screen;
                    assert!(new, "{} at {}: sent twice", case["name"], step["at"]);
                    screen = next;
                }
            }
            let held = match step.get("end") {
                Some(_) => filter.finish(DraftTarget::All),
                None => filter.due(now),
            };
            for (_, shown) in held {
                assert_ne!(shown, screen, "{} at {}: sent twice", case["name"], step["at"]);
                screen = shown;
            }
            let wake = filter
                .next_due()
                .map(|due| due.duration_since(start).as_millis() as u64);
            let want = &step[mode.id()];
            assert_eq!(
                serde_json::json!([screen, wake]),
                *want,
                "{} at {}",
                case["name"],
                step["at"]
            );
        }
    }
}

#[test]
fn the_filter_shows_what_the_reveal_fixtures_say() {
    for mode in ReplyStreaming::ALL {
        play_fixtures(mode);
    }
}

#[test]
fn finishing_a_target_flushes_only_its_held_drafts() {
    let mut filter = ReplyFilter::default();
    let start = Instant::now();
    let sub: Key = ("s:0".into(), Some("toolu_1".into()));
    filter.delta(ReplyStreaming::Paragraph, &key(), "Main half", start);
    filter.delta(ReplyStreaming::Paragraph, &sub, "Sub half", start);
    // Finishing the lead leaves the sub-agent's text held.
    assert_eq!(filter.finish(DraftTarget::Lead), vec![(key(), "Main half".to_string())]);
    assert_eq!(filter.finish(DraftTarget::All), vec![(sub, "Sub half".to_string())]);
    assert!(filter.finish(DraftTarget::All).is_empty());
}

#[test]
fn a_final_text_forgets_its_message() {
    let mut filter = ReplyFilter::default();
    filter.delta(ReplyStreaming::Paragraph, &key(), "Half", Instant::now());
    filter.discard(DraftTarget::Item {
        id: &key().0,
        parent: None,
    });
    assert_eq!(filter.next_due(), None);
    assert!(filter.finish(DraftTarget::All).is_empty());
}

#[test]
fn a_reloaded_screen_gets_the_shown_text_again() {
    let mut filter = ReplyFilter::default();
    let start = Instant::now();
    filter.delta(ReplyStreaming::Paragraph, &key(), "A.\n\nB", start);
    filter.screen_reloaded(start);
    let resent = filter.due(start + RESEND_AFTER);
    assert_eq!(resent, vec![(key(), "A.\n\n".to_string())]);
    // "B" is still held, for its own idle flush.
    assert!(filter.next_due().is_some());
}

#[test]
fn a_mode_change_applies_to_the_next_text() {
    let mut filter = ReplyFilter::default();
    let now = Instant::now();
    assert_eq!(filter.delta(ReplyStreaming::Paragraph, &key(), "Half", now), None);
    assert_eq!(
        filter.delta(ReplyStreaming::Word, &key(), "Half more", now).as_deref(),
        Some("Half more")
    );
}
