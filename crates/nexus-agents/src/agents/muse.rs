use crate::{AgentEntry, AgentT, Billing, Identity, Install, Platform, Profile, Session, SignIn};

/// Muse Code's CLI (`muse`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Muse;

impl Muse {
    pub const MIN_VERSION: (u64, u64, u64) = (1, 5, 1);
}

impl AgentT for Muse {
    fn entry(&self) -> &'static AgentEntry {
        &MUSE
    }
}

static MUSE: AgentEntry = AgentEntry {
    // https://dev.meta.ai/docs/muse-code
    // https://dev.meta.ai/docs/muse-code/auth#billing-and-plans
    identity: Identity {
        id: "muse",
        executable: "muse",
        name: "Muse Code",
        vendor: "Meta",
        plan: "Muse Code",
    },
    // https://dev.meta.ai/docs/muse-code#install
    install: Install {
        command: "curl -fsSL https://dev.meta.ai/install.sh | bash",
        dirs: &[],
    },
    // https://dev.meta.ai/docs/muse-code/auth
    // https://dev.meta.ai/docs/muse-code/subscriptions#understand-your-usage-allowance
    sign_in: SignIn {
        login: "muse login",
        login_status: "muse usage --json",
        logout: "muse logout",
        status_args: Some(&["usage", "--json"]),
        status_timeout: std::time::Duration::from_secs(5),
        status_min_version: Some(Muse::MIN_VERSION),
        status_sign_in_prompt: None,
        token_var: None,
    },
    // https://dev.meta.ai/docs/muse-code/auth#use-an-api-key
    billing: Billing {
        configured_provider: None,
        gateway: None,
        accepts_subscription_usage: true,
        plan_overrides: &["META_API_KEY"],
    },
    // https://dev.meta.ai/docs/muse-code/configuration#the-settings-file
    // XDG_CONFIG_HOME supplies the parent of the Muse profile.
    profile: Profile {
        var: None,
        dir: ".config/muse",
        skills: None,
        instructions: None,
    },
    session: Session {
        permission_settings: None,
        // https://dev.meta.ai/docs/muse-code#install
        platforms: if cfg!(feature = "muse") {
            &[Platform::MacOs, Platform::Linux, Platform::Windows]
        } else {
            &[]
        },
        cli_launcher: false,
        legacy_access: false,
        // https://dev.meta.ai/docs/muse-code/changelog
        resume: "resume {id}",
        // https://dev.meta.ai/docs/muse-code
        example: "exec \"hello\"",
    },
};

#[cfg(all(test, not(feature = "muse")))]
mod tests {
    use super::*;

    #[test]
    fn default_build_cannot_offer_muse() {
        assert!(Muse.entry().session.platforms.is_empty());
        assert!(crate::Agent::parse("muse").is_none());
    }
}
