//! Gateway mints this token for one agent session's model calls and usage reports.
//! Claude Code and Codex use it when Gateway returns it. Otherwise they use the machine key.
//! OpenCode uses its own machine-key variable.

use super::*;

pub(super) struct AgentSession;

impl CredentialKind for AgentSession {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[
            (
                Holder::Agent,
                Delivery::ModelSlot {
                    name: ANTHROPIC_AUTH_ENV,
                    token: ModelToken::Launch(LaunchToken::Session),
                },
            ),
            (
                Holder::Agent,
                Delivery::ModelSlot {
                    name: NEXUS_API_KEY_ENV,
                    token: ModelToken::Launch(LaunchToken::Session),
                },
            ),
            (
                Holder::Agent,
                Delivery::PlanUsageHeader {
                    name: OTEL_LOGS_HEADERS_ENV,
                    token: LaunchToken::Session,
                },
            ),
        ]
    }

    fn custody(&self) -> Custody {
        Custody::Minted
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::SetBy("Gateway")
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
