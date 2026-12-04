//! The person's GitHub token grants the access GitHub gives it. This delivery is due for removal.
//! Desktop stores the token in its keychain. Its settings store only a hint.
//! Gateway uses the header for a repository access check and does not retain it.
//! Host provisioning sends the token to set up GitHub CLI and git.

use super::*;

pub const KEYCHAIN_ACCOUNT: &str = "cloud-github";
pub const GH_TOKEN_ENV: &str = "GH_TOKEN";
pub const GITHUB_TOKEN_ENV: &str = "GITHUB_TOKEN";
pub const ENV_NAMES: [&str; 2] = [GH_TOKEN_ENV, GITHUB_TOKEN_ENV];
pub const TOKEN_HEADER: &str = "x-nexus-github-token";

pub(super) struct PersonGithub;

impl CredentialKind for PersonGithub {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[
            (Holder::Device, Delivery::Keychain(KEYCHAIN_ACCOUNT)),
            (Holder::Device, Delivery::Header(TOKEN_HEADER)),
            (Holder::Host, Delivery::Provision),
            (
                Holder::Host,
                Delivery::File {
                    path: AGENT_ENV_PATH,
                    mode: PRIVATE_FILE_MODE,
                    pointer_env: None,
                },
            ),
            (Holder::Agent, Delivery::Env(GH_TOKEN_ENV)),
            (Holder::Agent, Delivery::Env(GITHUB_TOKEN_ENV)),
            (Holder::Host, Delivery::GhLogin),
        ]
    }

    fn custody(&self) -> Custody {
        Custody::DeviceOnly {
            keychain_account: KEYCHAIN_ACCOUNT,
        }
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::SetBy("GitHub")
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
