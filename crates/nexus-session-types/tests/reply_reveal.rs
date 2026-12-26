//! Plays `fixtures/reply-reveal.json` against [`Reveal`]. The TypeScript copy plays the same file.

use nexus_session_types::reply_reveal::{ReplyStreaming, Reveal, SETTING_KEY};
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/reply-reveal.json")).expect("the fixture is JSON")
}

fn play(name: &str, steps: &Value, mode_of: impl Fn(&Value) -> ReplyStreaming, want_of: impl Fn(&Value) -> Value) {
    let mut reveal = Reveal::default();
    let mut text = String::new();
    for step in steps.as_array().expect("steps") {
        let at = step["at"].as_u64().expect("at");
        if let Some(whole) = step["text"].as_str() {
            text = whole.to_owned();
        }
        if let Some(more) = step["add"].as_str() {
            text.push_str(more);
        }
        if step.get("add").is_some() || step.get("text").is_some() {
            reveal.push(mode_of(step), &text, at);
        }
        if step.get("end").is_some() {
            reveal.end(at);
        }
        let shown = reveal.view(at);
        assert_eq!(
            serde_json::json!([shown.text, shown.wake_at]),
            want_of(step),
            "{name}, at {at} ms"
        );
    }
}

#[test]
fn every_case_in_every_mode() {
    for case in fixture()["cases"].as_array().expect("cases") {
        for mode in ReplyStreaming::ALL {
            let name = format!("{} ({})", case["name"], mode.id());
            play(&name, &case["steps"], |_| mode, |step| step[mode.id()].clone());
        }
    }
}

#[test]
fn a_mode_change_applies_to_the_next_text() {
    let mode = |step: &Value| ReplyStreaming::parse(step["mode"].as_str().expect("mode")).expect("a known mode");
    play("mode change", &fixture()["modeChange"]["steps"], mode, |step| {
        step["shows"].clone()
    });
}

#[test]
fn the_setting_reads_back() {
    let setting = &fixture()["setting"];
    assert_eq!(setting["key"], SETTING_KEY);
    assert_eq!(setting["default"], ReplyStreaming::default().id());
    let ids = ReplyStreaming::ALL.map(ReplyStreaming::id);
    assert_eq!(setting["ids"], serde_json::json!(ids));
    for mode in ReplyStreaming::ALL {
        // The desktop's settings file writes the serde name.
        assert_eq!(serde_json::to_value(mode).expect("a mode is JSON"), mode.id());
        assert_eq!(ReplyStreaming::parse(mode.id()), Some(mode));
        assert_eq!(ReplyStreaming::from_u8(mode.to_u8()), mode);
    }
    for id in setting["unknown"].as_array().expect("unknown") {
        assert_eq!(ReplyStreaming::parse(id.as_str().expect("an id")), None);
    }
}
