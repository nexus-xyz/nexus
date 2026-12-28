use crate::{AgentEntry, AgentT, Billing, Identity, Install, Platform, Profile, Session, SignIn};

/// Mistral Vibe's CLI (`vibe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vibe;

impl AgentT for Vibe {
    fn entry(&self) -> &'static AgentEntry {
        &VIBE
    }
}

static VIBE: AgentEntry = AgentEntry {
    // https://docs.mistral.ai/vibe/code/vs-code-extension
    identity: Identity {
        id: "vibe",
        executable: "vibe",
        name: "Mistral Vibe",
        vendor: "Mistral AI",
        plan: "Mistral Vibe",
    },
    // The installer provides both `vibe` and `vibe-acp`.
    // https://docs.mistral.ai/vibe/code/cli
    install: Install {
        command: "curl -LsSf https://mistral.ai/vibe/install.sh | bash",
        dirs: &[],
    },
    // https://docs.mistral.ai/vibe/code/cli
    // https://docs.mistral.ai/vibe/code/cli/api-keys-profiles
    sign_in: SignIn {
        login: "vibe --setup",
        login_status: "vibe, then /whoami",
        logout: "vibe logout",
        status_args: None,
        status_timeout: std::time::Duration::ZERO,
        status_min_version: None,
        status_sign_in_prompt: None,
        token_var: None,
    },
    // https://docs.mistral.ai/vibe/code/cli/api-keys-profiles
    billing: Billing {
        configured_provider: None,
        gateway: None,
        accepts_subscription_usage: true,
        estimates_call_cost: false,
        plan_overrides: &["MISTRAL_API_KEY", "VIBE_AUTH_MECHANISM"],
    },
    // https://docs.mistral.ai/vibe/code/cli/configuration#vibe-home-directory
    profile: Profile {
        var: Some("VIBE_HOME"),
        dir: ".vibe",
        skills: None,
        instructions: None,
    },
    session: Session {
        permission_settings: None,
        platforms: if cfg!(feature = "vibe") {
            &[Platform::MacOs, Platform::Linux, Platform::Windows]
        } else {
            &[]
        },
        cli_launcher: false,
        legacy_access: false,
        // https://docs.mistral.ai/vibe/code/cli/commands-shortcuts
        resume: "--resume {id}",
        // https://docs.mistral.ai/vibe/code/cli/work-with-cli
        example: "-p \"hello\"",
    },
};
