use crate::{AgentEntry, AgentT, Billing, Identity, Install, Profile, Session, SignIn};

/// Muse Code's CLI (`muse`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Muse;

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
    // https://dev.meta.ai/docs/muse-code/cloud-providers/azure
    sign_in: SignIn {
        login: "muse login",
        login_status: "muse",
        logout: "muse logout",
        status_args: None,
        status_timeout: std::time::Duration::ZERO,
        status_min_version: None,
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
        platforms: &[],
        cli_launcher: false,
        legacy_access: false,
        // https://dev.meta.ai/docs/muse-code/changelog
        resume: "resume {id}",
        // https://dev.meta.ai/docs/muse-code
        example: "exec \"hello\"",
    },
};
