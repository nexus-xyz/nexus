//! The preview's sample chats: what the app shows on a host without nexus.inc's sign-in, so its drawing can be
//! checked anywhere. Nothing here reaches Nexus. The chats are session stores like any other, and an answer comes in the
//! pushes a server sends, so the preview streams text as the real app does.

use std::time::Duration;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::facts::TextKind;
use nexus_protocol::rows::SessionRow;
use nexus_protocol::session::{Delta, SessionDelta, SessionEvents, SessionLive, SessionPush, SubscriptionEnded};
use nexus_session_store::SessionStore;
use serde_json::{Value, json};

/// The preview's written answer.
pub const ANSWER: &str = "This is a preview without a Nexus sign-in, so this answer is written by the page itself. \
Open nexus.inc while signed in to chat with Nexus for real.\n\nEverything you see here is drawn by GPUI, the \
same UI framework the desktop app uses, running as WebAssembly and painting with WebGPU (or WebGL2 when the browser \
has no WebGPU).";

/// Between two pieces of the answer.
pub const GAP: Duration = Duration::from_millis(28);

const AT: &str = "2026-12-21T07:00:00Z";

pub fn rows() -> Vec<SessionRow> {
    [
        ("preview-1", "Plan the launch week"),
        ("preview-2", "Summarise the Gateway changes"),
        ("preview-3", "Draft the release notes"),
    ]
    .into_iter()
    .filter_map(|(id, title)| {
        let row = json!({
            "id": id, "kind": "chat", "title": title, "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
            "where": {"kind": "cloud"}, "org": null, "project": null, "agent": null, "model": null, "parent": null,
            "archived": false, "createdAt": AT, "updatedAt": AT,
        });
        serde_json::from_value(row).ok()
    })
    .collect()
}

/// Sample chat `id`, or one that is not there. An empty `id` is a new chat.
pub fn chat(id: &str) -> SessionStore {
    if !id.is_empty() && !rows().iter().any(|row| row.id == id) {
        let mut store = SessionStore::new(id);
        let error = ErrorObject::new("session_not_found", "No such session.");
        store.apply(SessionPush::Ended(SubscriptionEnded { error }));
        return store;
    }
    let words: &[(bool, &str)] = match id {
        "" => &[],
        "preview-1" => &[
            (true, "What should we ship first in launch week?"),
            (
                false,
                "Start with the pieces people touch on day one: sign-in, the first session and the install. Then the pieces that make them come back: shared sessions and the catalog.",
            ),
        ],
        "preview-2" => &[
            (true, "Summarise this week's Gateway changes."),
            (
                false,
                "Three things changed:\n\n- **Chat history** is kept per machine.\n- Catalog items have signed install \
                 links.\n- Referral handles are live in production.\n\nPublish a skill from a terminal:\n\n```sh\nnexus \
                 publish ./my-skill\n```",
            ),
        ],
        _ => &[
            (true, "Draft the release notes for the desktop beta."),
            (
                false,
                "Nexus Desktop beta: faster rendering, a new settings layout, and sessions that resume after a restart.",
            ),
        ],
    };
    store(id, words)
}

/// A chat at rest with these messages: whether the person wrote each, and its text.
pub fn store(id: &str, messages: &[(bool, &str)]) -> SessionStore {
    let mut store = SessionStore::new(id);
    for (at, (mine, text)) in messages.iter().enumerate() {
        let event = if *mine {
            json!({"kind": "user", "text": text})
        } else {
            text_event(&format!("m_{at}"), text)
        };
        store.apply(Step::Event(event).push(&store));
    }
    let live = SessionLive {
        session: id.to_owned(),
        head: store.after(),
        partials: Vec::new(),
        prompts: Vec::new(),
        turn: None,
        queue: None,
        requests: None,
        actions: None,
        first_message: None,
    };
    store.apply(SessionPush::Live(live));
    store
}

fn text_event(id: &str, text: &str) -> Value {
    json!({"kind": "text", "id": id, "text": text, "parent": null})
}

/// One push of a session, before it has its session and its number.
#[derive(Debug, Clone)]
pub enum Step {
    Event(Value),
    /// The whole text so far of the item with this id.
    Text(String, String),
}

impl Step {
    pub fn push(self, store: &SessionStore) -> SessionPush {
        let session = store.session().to_owned();
        match self {
            Step::Event(event) => {
                let stored = json!({"seq": store.after().0 + 1, "at": AT, "event": event});
                SessionPush::Events(SessionEvents {
                    session,
                    events: serde_json::from_value(stored).into_iter().collect(),
                })
            }
            Step::Text(id, text) => SessionPush::Delta(SessionDelta {
                session,
                delta: Delta {
                    id,
                    text,
                    offset: None,
                    parent: None,
                    kind: Some(TextKind::Text),
                },
            }),
        }
    }
}

/// The pushes that answer `question`.
pub fn answer(question: &str) -> Vec<Step> {
    let id = nexus_protocol_client::Client::new_key();
    let turn = format!("tu_{id}");
    let mut text = String::new();
    let mut steps = vec![
        Step::Event(json!({"kind": "user", "text": question})),
        Step::Event(json!({"kind": "turnStart", "turnId": turn})),
    ];
    for word in ANSWER.split_inclusive(' ') {
        text.push_str(word);
        steps.push(Step::Text(id.clone(), text.clone()));
    }
    steps.push(Step::Event(text_event(&id, ANSWER)));
    steps.push(Step::Event(json!({
        "kind": "turnEnd", "turnId": turn, "status": "completed", "costUsd": null, "durationMs": 0, "error": null,
    })));
    steps
}
