use super::*;
use serde_json::json;

const SERVERS: &[&str] = &["nexus", "nexus_app", "nexus_browser"];

#[test]
fn stale_allow_entries_can_be_removed_without_touching_other_rules() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("config.json");
    let desired = ["mcp(nexus/recall)".to_string()];
    let stale = [
        "mcp(nexus/oldRead)",
        "mcp(nexus_app/terminal_run)",
        "mcp(nexus_browser/old-read)",
    ];
    let kept = [
        "mcp(nexus/*)",
        "mcp(nexus_app/terminal_*)",
        "mcp(custom/oldRead)",
        "command(rg)",
    ];
    let allow: Vec<_> = [desired[0].as_str()].into_iter().chain(stale).chain(kept).collect();
    let mut config = json!({
        "userSettings": {
            "globalPermissionGrants": {
                "allow": allow,
                "ask": [stale[0]],
                "deny": [stale[1]]
            }
        }
    });
    fs::write(&path, config.to_string()).expect("write");
    let status = inspect(&path, &desired, SERVERS).expect("inspect");
    assert_eq!(status.stale, stale);
    assert_eq!(status.present, desired);

    let reviewed: Vec<_> = status.removable_rules().cloned().collect();
    let after = remove(&path, &desired, SERVERS, &reviewed).expect("remove");
    assert!(after.stale.is_empty());
    assert!(after.present.is_empty());
    assert_eq!(after.covered_by, ["mcp(nexus/*)"]);
    config["userSettings"]["globalPermissionGrants"]["allow"] = json!(kept);
    assert_eq!(read_doc(&path).expect("read"), config);
}

#[test]
fn remove_preserves_stale_rules_added_after_the_preview() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("config.json");
    let reviewed = ["mcp(nexus_app/oldRead)".to_string()];
    let newly_saved = "mcp(nexus_browser/anotherRead)";
    let config = json!({
        "userSettings": {
            "globalPermissionGrants": {"allow": [reviewed[0], newly_saved]}
        }
    });
    fs::write(&path, config.to_string()).expect("write");

    let after = remove(&path, &[], SERVERS, &reviewed).expect("remove");
    assert_eq!(after.stale, [newly_saved]);
}
