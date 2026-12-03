use super::{McpDelivery, Values, harness};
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

    let expected = [
        (Claude, Args, true),
        (Codex, Args, true),
        (Nexus, NotOffered, true),
        (Antigravity, Session, false),
        #[cfg(feature = "cursor")]
        (Cursor, NotOffered, false),
        #[cfg(feature = "opencode")]
        (Opencode, NotOffered, false),
        #[cfg(feature = "grok")]
        (Grok, Session, false),
    ];

    let actual = SessionAgent::ALL.map(|agent| {
        let harness = harness(agent);
        let delivery = match harness.mcp_servers(&[], &Values::new()) {
            McpDelivery::Args { .. } => Args,
            McpDelivery::Session(_) => Session,
            McpDelivery::NotOffered => NotOffered,
        };
        (agent, delivery, harness.app_tools().offered())
    });
    assert_eq!(actual.as_slice(), expected.as_slice());
}
