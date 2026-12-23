//! The conformance scenarios: they parse, they send real envelopes, and together they cover the subjects the spec needs.
//! The fake servers play them: `crates/nexus-protocol-fake` and `packages/kit/src/protocol/fake-server.ts`.

use std::collections::BTreeSet;
use std::path::Path;

use nexus_protocol::ClientFrame;
use nexus_protocol::conformance::{Step, load_dir};

#[test]
fn scenarios_send_real_frames_and_cover_the_subjects() {
    let scenarios = load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance")).expect("scenarios");
    assert!(scenarios.len() >= 62, "only {} scenarios", scenarios.len());
    let mut covered = BTreeSet::new();
    for scenario in &scenarios {
        covered.extend(scenario.covers.iter().map(String::as_str));
        for step in &scenario.steps {
            if let Step::Send(frame) = step {
                serde_json::from_value::<ClientFrame>(frame.clone())
                    .unwrap_or_else(|error| panic!("{}: {frame} is not a client frame: {error}", scenario.name));
            }
        }
    }
    for subject in [
        "hello",
        "versions",
        "errors",
        "resume",
        "lagged",
        "deltas",
        "idempotency",
        "prompts",
        "closeCodes",
        "subscriptionEnded",
        "turns",
        "queue",
        "lists",
        "order",
        "workspace",
        "terminals",
        "paths",
        "paging",
        "sizes",
        "fileChanged",
        "access",
        "start",
        "tools",
        "ui",
        "computer",
        "chatSettings",
        "signIn",
        "projects",
        "messageId",
    ] {
        assert!(covered.contains(subject), "no scenario covers {subject}");
    }
}
