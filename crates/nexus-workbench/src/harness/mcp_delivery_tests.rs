use super::{McpDelivery, McpServer, Values, harness};
use crate::event::SessionAgent;

#[derive(Debug, PartialEq, Eq)]
enum Delivery {
    Args,
    Session,
    NotOffered,
}

#[test]
fn lists_each_agents_mcp_delivery() {
    use Delivery::{Args, NotOffered, Session};
    use SessionAgent::*;

    let servers = [McpServer {
        name: "sample".into(),
        enabled: true,
        command: Some("sample-mcp".into()),
        args: Vec::new(),
        url: None,
        secrets: Vec::new(),
        tool_timeout_sec: None,
        plugin: None,
    }];
    let values = Values::new();

    // Agent, configured servers, launcher, app tools.
    let expected = [
        (Claude, Args, true, true),
        (Codex, Args, false, true),
        (Nexus, NotOffered, false, true),
        (Antigravity, Session, false, false),
        #[cfg(feature = "cursor")]
        (Cursor, NotOffered, false, false),
        #[cfg(feature = "opencode")]
        (Opencode, NotOffered, false, false),
        #[cfg(feature = "grok")]
        (Grok, Session, false, false),
    ];

    let actual = SessionAgent::ALL.map(|agent| {
        let harness = harness(agent);
        let delivery = match harness.mcp_servers(&servers, &values) {
            McpDelivery::Args { .. } => Args,
            McpDelivery::Session(_) => Session,
            McpDelivery::NotOffered => NotOffered,
        };
        (
            agent,
            delivery,
            harness.mcp_launcher("nexus", &servers, &values).is_some(),
            harness.app_tools().offered(),
        )
    });
    assert_eq!(actual.as_slice(), expected.as_slice());
}
