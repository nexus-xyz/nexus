//! Plays `fixtures/session/*.json`, which the TypeScript copy plays too, and follows a real session store once.

use nexus_protocol::rows::SessionRow;
use nexus_protocol::session::{Delta, EventBody, SessionEvents, SessionLive, SessionPush, StoredEvent};
use nexus_protocol::turns::TurnState;
use nexus_protocol::wire::{Seq, Time};
use nexus_session_store::SessionStore;
use nexus_session_types::reply_reveal::ReplyStreaming;
use nexus_view_models::session::{Draft, Input, Row, SessionView, Setting, Settings, Status};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
struct Streams {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    mode: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    at: u64,
    /// The texts that stream now. Absent: as they were.
    partials: Option<Vec<Text>>,
    /// The events stored since.
    #[serde(default)]
    events: Vec<Value>,
    #[serde(default)]
    stop: bool,
    expect: Expect,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Text {
    id: String,
    parent: Option<String>,
    text: String,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expect {
    drafts: Vec<Text>,
    wake_at: Option<u64>,
}

fn stored(seq: usize, event: &Value) -> StoredEvent {
    StoredEvent {
        seq: Seq(seq as u64),
        at: Time("2026-12-01T00:00:00Z".into()),
        turn: None,
        message_id: None,
        event: serde_json::from_value(event.clone()).expect("an event"),
    }
}

fn shown(view: &SessionView, now: u64) -> Expect {
    let streaming = view.streaming(now);
    let text = |draft: &Draft<'_>| Text {
        id: draft.id.to_owned(),
        parent: draft.parent.map(str::to_owned),
        text: draft.text.to_owned(),
    };
    Expect {
        drafts: streaming.drafts.iter().map(text).collect(),
        wake_at: streaming.wake_at,
    }
}

#[test]
fn replies_that_stream_show_by_the_persons_choice() {
    let file: Streams = serde_json::from_str(include_str!("../fixtures/session/streaming.json")).expect("a file");
    for case in file.cases {
        let mode = ReplyStreaming::parse(&case.mode).expect("a mode");
        let mut view = SessionView::default();
        let (mut events, mut partials) = (Vec::new(), Vec::new());
        for step in case.steps {
            let changed = step.partials.is_some() || !step.events.is_empty();
            for event in &step.events {
                let event = stored(events.len() + 1, event);
                assert!(
                    matches!(event.event, EventBody::Known(_)),
                    "{}: a known event",
                    case.name
                );
                events.push(event);
            }
            partials = step.partials.unwrap_or(partials);
            if changed {
                let drafts = partials.iter().map(|text: &Text| Draft {
                    id: &text.id,
                    parent: text.parent.as_deref(),
                    text: &text.text,
                });
                let input = Input {
                    events: &events,
                    partials: drafts.collect(),
                    ..Input::default()
                };
                view.update(&input, mode, step.at);
            }
            if step.stop {
                view.stop(step.at);
            }
            assert_eq!(shown(&view, step.at), step.expect, "{} at {}", case.name, step.at);
        }
    }
}

#[derive(Deserialize)]
struct Words {
    status: Vec<StatusCase>,
    events: Vec<EventCase>,
}

#[derive(Deserialize)]
struct StatusCase {
    name: String,
    #[serde(default)]
    prompts: usize,
    turn: Option<Turn>,
    ended: Option<String>,
    expect: Option<Label>,
}

#[derive(Deserialize)]
struct Turn {
    state: TurnState,
    error: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Label {
    label: String,
    detail: Option<String>,
}

#[derive(Deserialize)]
struct EventCase {
    name: String,
    event: Value,
    note: Option<String>,
}

#[test]
fn a_session_and_its_events_read_in_words() {
    let file: Words = serde_json::from_str(include_str!("../fixtures/session/words.json")).expect("a file");
    for case in file.status {
        let status = Status::of(&Input {
            prompts: case.prompts,
            turn: case.turn.as_ref().map(|turn| (&turn.state, turn.error.as_deref())),
            ended: case.ended.as_deref(),
            ..Input::default()
        });
        let label = status.label().map(|label| Label {
            label: label.to_owned(),
            detail: status.detail().map(str::to_owned),
        });
        assert_eq!(label, case.expect, "{}", case.name);
    }
    for case in file.events {
        let event = stored(1, &case.event);
        let note = match Row::of(&event) {
            Row::Event(_) => None,
            Row::Note(note) => Some(note),
        };
        assert_eq!(note, case.note, "{}", case.name);
    }
}

#[derive(Deserialize)]
struct SettingsCase {
    name: String,
    row: Map<String, Value>,
    expect: Map<String, Value>,
}

#[derive(Deserialize)]
struct SettingsFile {
    cases: Vec<SettingsCase>,
}

#[test]
fn a_row_says_the_settings_in_force() {
    let file: SettingsFile = serde_json::from_str(include_str!("../fixtures/session/settings.json")).expect("a file");
    for case in file.cases {
        let mut row = json!({
            "id": "s", "kind": "code", "title": "", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
            "where": {"kind": "cloud"}, "archived": false,
            "createdAt": "2026-12-01T00:00:00Z", "updatedAt": "2026-12-01T00:00:00Z",
        });
        row.as_object_mut().expect("an object").extend(case.row);
        let row: SessionRow = serde_json::from_value(row).expect("a session row");
        let settings = Settings::of(&row);
        let mut said = Map::new();
        for (name, setting) in [
            ("model", settings.model),
            ("effort", settings.effort),
            ("mode", settings.mode),
        ] {
            match setting {
                Setting::Is(value) => said.insert(name.into(), value.into()),
                Setting::Default => said.insert(name.into(), Value::Null),
                Setting::Unknown => None,
            };
        }
        if let Some(fast) = settings.fast {
            said.insert("fast".into(), fast.into());
        }
        assert_eq!(said, case.expect, "{}", case.name);
    }
}

#[test]
fn the_view_follows_a_session_store() {
    let mut store = SessionStore::new("s");
    let events = vec![
        stored(1, &json!({"kind": "turnStart", "turnId": "t"})),
        stored(2, &json!({"kind": "notice", "text": "Hello"})),
    ];
    store.apply(SessionPush::Events(SessionEvents {
        session: "s".into(),
        events,
    }));
    store.apply(SessionPush::Live(SessionLive {
        session: "s".into(),
        head: Seq(2),
        partials: vec![Delta {
            id: "m".into(),
            text: "One.\n\nTw".into(),
            offset: None,
            parent: None,
            kind: None,
        }],
        prompts: Vec::new(),
        turn: Some(serde_json::from_value(json!({"id": "t", "state": "running"})).expect("a turn")),
        queue: None,
        requests: None,
        actions: None,
        first_message: None,
    }));

    let mut view = SessionView::default();
    let input = Input::from(&store);
    view.update(&input, ReplyStreaming::Paragraph, 0);
    assert_eq!(Status::of(&input), Status::Working);
    assert_eq!(input.events.len(), 2);
    // To join counts as the reply's last change: what is held shows after the usual pause.
    assert_eq!(view.streaming(0).drafts[0].text, "One.\n\n");
    assert_eq!(view.streaming(0).wake_at, Some(800));
}
