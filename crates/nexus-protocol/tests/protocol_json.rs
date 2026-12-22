//! `protocol.json` is what the crate's types generate, as committed. Apps, Gateway and third parties read the file.

use std::path::Path;

#[test]
fn protocol_json_is_fresh() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("protocol.json");
    let generated = nexus_protocol::schema::protocol_json_text();
    if std::env::var("NEXUS_WRITE_PROTOCOL").as_deref() == Ok("1") {
        std::fs::write(&path, &generated).expect("write protocol.json");
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "{} is stale. Run `NEXUS_WRITE_PROTOCOL=1 cargo test --locked -p nexus-protocol --test protocol_json` \
         and commit the file",
        path.display()
    );
}
