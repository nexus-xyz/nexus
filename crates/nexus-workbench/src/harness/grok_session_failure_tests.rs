use super::*;
use serde_json::json;

#[test]
fn recognizes_only_the_grok_bind_failure() {
    let message = "workspace session not found: test-session — call bind_local_session() first";
    assert!(is_bind_error(
        &json!({"error": "tool_execution_failed", "message": message})
    ));
    assert!(!is_bind_error(
        &json!({"error": "tool_execution_failed", "message": "File not found"})
    ));
    assert!(!is_bind_error(
        &json!({"type": "MCP", "output": {"OkayOutput": message}})
    ));
    assert!(!is_bind_error(&json!({"error": "other", "message": message})));
}

#[test]
fn notice_uses_the_supplied_path_and_filesystem_reading() {
    assert_eq!(
        format_notice(
            Path::new("/custom/tmp"),
            Some(FreeSpace {
                inodes: 0,
                bytes: 6_100_000_000,
            }),
        ),
        "Grok could not set up its session, so its tools can't run. \
         Check that /custom/tmp has free space and inodes, then start the session again.\n\
         /custom/tmp: 0 inodes free, 6.1 GB free"
    );
}

#[test]
fn notice_omits_an_unavailable_filesystem_reading() {
    assert_eq!(
        format_notice(Path::new("/tmp"), None),
        "Grok could not set up its session, so its tools can't run. \
         Check that /tmp has free space and inodes, then start the session again."
    );
}
