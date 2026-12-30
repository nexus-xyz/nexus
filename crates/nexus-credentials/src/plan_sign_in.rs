//! Claude Code uses the setup token to sign in to the person's Anthropic plan.
//! Anthropic sets its lifetime. See its [authentication guide](https://code.claude.com/docs/en/authentication).

use super::*;

pub const ANTHROPIC_ACCOUNT: &str = "cloud-claude";
pub const ANTHROPIC_TOKEN_ENV: &str = "CLAUDE_CODE_OAUTH_TOKEN";
pub const ANTHROPIC_TERMS: &str = "https://code.claude.com/docs/en/legal-and-compliance";

pub(super) struct Anthropic;

impl CredentialKind for Anthropic {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[
            (Holder::Device, Delivery::Keychain(ANTHROPIC_ACCOUNT)),
            // Sealed by the person's app for a machine whose session runs on this plan: only that host opens it.
            (Holder::Host, Delivery::Memory),
            (Holder::Host, Delivery::Provision),
            (
                Holder::Host,
                Delivery::File {
                    path: AGENT_ENV_PATH,
                    mode: PRIVATE_FILE_MODE,
                    pointer_env: None,
                },
            ),
            (Holder::Agent, Delivery::Env(ANTHROPIC_TOKEN_ENV)),
        ]
    }

    fn custody(&self) -> Custody {
        Custody::DeviceOnly {
            keychain_account: ANTHROPIC_ACCOUNT,
        }
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::SetBy("Anthropic")
    }

    fn terms(&self) -> Option<&'static str> {
        Some(ANTHROPIC_TERMS)
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        Some(looks_like_setup_token)
    }
}

/// Check the format that `claude setup-token` prints.
pub fn looks_like_setup_token(value: &str) -> bool {
    let Some(rest) = value.trim().strip_prefix("sk-ant-oat") else {
        return false;
    };
    let mut chars = rest.chars();
    let two_digits =
        chars.next().is_some_and(|c| c.is_ascii_digit()) && chars.next().is_some_and(|c| c.is_ascii_digit());
    let rest = chars.as_str();
    two_digits
        && rest.starts_with('-')
        && rest[1..].len() >= 20
        && rest[1..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
