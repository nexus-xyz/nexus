//! Plays every fixture in `fixtures/` against the store. `fixtures/README.md` says what a step and a part mean.

use std::path::Path;

use nexus_protocol::Push;
use nexus_protocol::session::{SessionPush, StoredEvent};
use nexus_protocol::wire::Seq;
use nexus_session_store::{Applied, Phase, SessionStore};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
struct Case {
    name: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    #[serde(flatten)]
    action: Action,
    applied: Option<String>,
    #[serde(default)]
    expect: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Push(Push),
    WatchAgain(()),
    Reset(()),
    /// The server took the watch, after this event.
    Started(Seq),
    /// Older events, from `listSessionEvents`.
    Earlier(Vec<StoredEvent>),
}

fn part(store: &SessionStore, name: &str) -> Value {
    match name {
        "seqs" => json!(store.events().iter().map(|event| event.seq).collect::<Vec<_>>()),
        "after" => json!(store.after()),
        "start" => json!(store.start()),
        "phase" => match store.phase() {
            Phase::CatchingUp => json!("catchingUp"),
            Phase::Live => json!("live"),
            Phase::Ended(error) => json!(error.code),
        },
        "partials" => store
            .partials()
            .iter()
            .map(|item| json!([item.id, item.text]))
            .collect(),
        "partialKinds" => store.partials().iter().map(|item| json!(item.kind)).collect(),
        "questions" => json!(store.prompts()[0].questions),
        "prompts" => store.prompts().iter().map(|prompt| json!(prompt.request_id)).collect(),
        "asks" => store
            .prompts()
            .iter()
            .map(|prompt| json!([prompt.kind, prompt.feature]))
            .collect(),
        "options" => store.prompts()[0]
            .options
            .iter()
            .map(|option| json!(option.decision))
            .collect(),
        "turn" => json!(store.current_turn().map(|turn| &turn.id)),
        "requests" => store.requests().map_or(Value::Null, |requests| {
            requests.iter().map(|request| json!(request.id)).collect()
        }),
        "actions" => store.actions().iter().map(|action| json!(action.run)).collect(),
        "queue" => store.queue().map_or(Value::Null, |queue| {
            queue.iter().map(|message| json!(message.text)).collect()
        }),
        "turns" => store.turns().iter().map(|turn| json!([turn.id, turn.state])).collect(),
        other => panic!("the store has no part `{other}`"),
    }
}

fn play(case: &Case) -> Result<(), String> {
    let mut store = SessionStore::new("cs_a");
    for (index, step) in case.steps.iter().enumerate() {
        let fail = |message: String| Err(format!("step {}: {message}", index + 1));
        let applied = match &step.action {
            Action::Push(push) => match SessionPush::read(push.clone()) {
                Ok(Some(push)) => Some(store.apply(push)),
                other => return fail(format!("the push does not read: {other:?}")),
            },
            Action::WatchAgain(()) => {
                store.watch_again();
                None
            }
            Action::Reset(()) => {
                store.reset();
                None
            }
            Action::Started(after) => {
                store.started(*after);
                None
            }
            Action::Earlier(events) => Some(match store.take_earlier(events.clone()) {
                true => Applied::Changed,
                false => Applied::Unchanged,
            }),
        };
        let applied = applied.map(|applied| match applied {
            Applied::Unchanged => "unchanged",
            Applied::Changed => "changed",
            Applied::WatchAgain => "watchAgain",
        });
        if let Some(want) = &step.applied
            && applied != Some(want.as_str())
        {
            return fail(format!("applied: expected {want}, got {applied:?}"));
        }
        for (name, want) in &step.expect {
            let got = part(&store, name);
            if got != *want {
                return fail(format!("{name}: expected {want}, got {got}"));
            }
        }
    }
    Ok(())
}

#[test]
fn the_store_plays_every_fixture() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let (mut played, mut failures) = (0, Vec::new());
    for entry in std::fs::read_dir(dir).expect("fixtures") {
        let path = entry.expect("a file").path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a readable fixture");
        let cases: Vec<Case> =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for case in &cases {
            played += 1;
            if let Err(error) = play(case) {
                failures.push(format!("{}, \"{}\": {error}", path.display(), case.name));
            }
        }
    }
    assert!(played >= 25, "only {played} cases");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
