//! Gateway mints the key when it creates a machine and revokes it when it deletes the machine.
//! The host and its agents run as the same OS user, so agents can read the host file.
//! With machine-token scope off (the default), the key acts as the person except for device changes.
//! With scope on, the key acts as the person on Gateway's agent routes, including model calls.
//! Elsewhere, scope limits the key to its own machine and session.
//! A key that names no machine acts as the person in both modes.

use super::*;

pub const CREDENTIALS_FILE: &str = "credentials";
pub const CREDENTIALS_PATH: &str = "~/.nexus/host/credentials";
pub const CLI_CONFIG_PATH: &str = "run/nexus-cli.json";
pub const CLI_CONFIG_ENV: &str = "NEXUS_CONFIG";
pub const OPENCODE_KEY_ENV: &str = "NEXUS_OPENCODE_API_KEY";
pub const CLOUD_TOOLS_ENV: &str = "NEXUS_MCP_TOKEN";

pub(super) struct MachineKey;

impl CredentialKind for MachineKey {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[
            (
                Holder::Host,
                Delivery::File {
                    path: CREDENTIALS_PATH,
                    mode: PRIVATE_FILE_MODE,
                    pointer_env: None,
                },
            ),
            (
                Holder::Agent,
                Delivery::File {
                    path: CREDENTIALS_PATH,
                    mode: PRIVATE_FILE_MODE,
                    pointer_env: None,
                },
            ),
            (
                Holder::Agent,
                Delivery::File {
                    path: CLI_CONFIG_PATH,
                    mode: PRIVATE_FILE_MODE,
                    pointer_env: Some(CLI_CONFIG_ENV),
                },
            ),
            (
                Holder::Agent,
                Delivery::ModelSlot {
                    name: ANTHROPIC_AUTH_ENV,
                    token: ModelToken::MachineFallback,
                },
            ),
            (
                Holder::Agent,
                Delivery::ModelSlot {
                    name: NEXUS_API_KEY_ENV,
                    token: ModelToken::MachineFallback,
                },
            ),
            (
                Holder::Agent,
                Delivery::ModelSlot {
                    name: OTEL_LOGS_HEADERS_ENV,
                    token: ModelToken::MachineFallback,
                },
            ),
            (Holder::Agent, Delivery::Env(OPENCODE_KEY_ENV)),
            (Holder::Agent, Delivery::Env(CLOUD_TOOLS_ENV)),
            (Holder::Agent, Delivery::Env(NEXUS_API_KEY_ENV)),
        ]
    }

    fn custody(&self) -> Custody {
        Custody::Minted
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::UntilRevoked
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
