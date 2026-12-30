use crate::{AgentEntry, AgentT, Billing, Identity, Install, Platform, Profile, Session, SignIn};

/// GitHub Copilot's CLI (`copilot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Copilot;

impl AgentT for Copilot {
    fn entry(&self) -> &'static AgentEntry {
        &COPILOT
    }
}

static COPILOT: AgentEntry = AgentEntry {
    // https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/authenticate-copilot-cli
    identity: Identity {
        id: "copilot",
        executable: "copilot",
        name: "GitHub Copilot",
        vendor: "GitHub",
        plan: "GitHub Copilot",
    },
    // https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli
    install: Install {
        command: "curl -fsSL https://gh.io/copilot-install | bash",
        dirs: &[],
    },
    // https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference
    sign_in: SignIn {
        login: "copilot login",
        login_status: "copilot",
        logout: "copilot, then /logout",
        status_args: None,
        status_timeout: std::time::Duration::ZERO,
        status_min_version: None,
        status_sign_in_prompt: None,
        token_var: None,
    },
    // https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference#environment-variables
    // GitHub documents these variables in `copilot help environment` (verified with 1.0.129).
    // Keep GH_TOKEN and GITHUB_TOKEN for gh and git in the agent's shell.
    billing: Billing {
        configured_provider: None,
        gateway: None,
        accepts_subscription_usage: true,
        // Copilot reports no cost of its own, and Nexus shows only the cost an agent reports.
        estimates_call_cost: false,
        plan_overrides: &[
            "COPILOT_PROVIDER_BASE_URL",
            "COPILOT_PROVIDER_API_KEY",
            "COPILOT_PROVIDER_API_KEY_COMMAND",
            "COPILOT_PROVIDER_BEARER_TOKEN",
            "COPILOT_PROVIDERS_CONFIG",
            "COPILOT_OFFLINE",
            "COPILOT_GITHUB_TOKEN",
        ],
    },
    // https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-programmatic-reference
    profile: Profile {
        var: Some("COPILOT_HOME"),
        dir: ".copilot",
        skills: None,
        instructions: None,
    },
    session: Session {
        permission_settings: None,
        platforms: if cfg!(feature = "copilot") {
            &[Platform::Linux, Platform::MacOs, Platform::Windows]
        } else {
            &[]
        },
        cli_launcher: false,
        legacy_access: false,
        // https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference
        resume: "--resume={id}",
        // https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-programmatic-reference
        example: "-p \"hello\"",
    },
};
