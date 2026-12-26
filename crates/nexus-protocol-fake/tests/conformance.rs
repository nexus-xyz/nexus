//! The fake server plays every conformance scenario. The TypeScript twin plays the same files in
//! `packages/kit/src/protocol/conformance.test.ts`.

use std::path::Path;

use nexus_protocol::conformance::{load_dir, run};
use nexus_protocol_fake::FakeServer;

#[test]
fn the_fake_plays_every_scenario() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nexus-protocol/conformance");
    let scenarios = load_dir(&dir).expect("scenarios");
    assert!(scenarios.len() >= 15, "only {} scenarios", scenarios.len());
    let failures: Vec<String> = scenarios
        .iter()
        .filter_map(|scenario| run(scenario, &mut FakeServer::new()).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
