use std::path::PathBuf;

use nexus_providers::{Credential, KeyVendor, Secret, UsageSink};

use super::*;
use crate::launch::{LaunchOptions, Route};

fn sink() -> UsageSink {
    UsageSink {
        core_url: "https://gateway.invalid".into(),
        token: Secret::new("nx_usage".into()),
        session_id: "s_1".into(),
    }
}

fn own_login() -> Credential {
    Credential::AgentLogin {
        account_dir: None,
        usage: Some(sink()),
    }
}

fn gateway() -> Credential {
    Credential::Gateway {
        core_url: "https://gateway.invalid".into(),
        token: Secret::new("nx_token".into()),
        session_id: "s_1".into(),
        team: None,
    }
}

fn local_model() -> Credential {
    Credential::Server {
        provider_id: "lm".into(),
        base_url: "http://127.0.0.1:1234/v1".into(),
        secret: None,
    }
}

/// The run as the launch makes it for `credential`, then made incognito. An error: the agent said no, and why.
fn run(agent: Agent, credential: Credential, args: &[&str]) -> Result<(Vec<String>, HashMap<String, String>), String> {
    let own = matches!(credential, Credential::AgentLogin { .. });
    let options = LaunchOptions {
        route: if matches!(credential, Credential::Gateway { .. }) {
            Route::Gateway
        } else {
            Route::Subscription
        },
        core_url: "https://gateway.invalid",
        api_key: "nx_token",
        session_id: "s_1",
        team: None,
        model: Some("m"),
        model_catalog: None,
        web_search: false,
        args: args.iter().map(|arg| arg.to_string()).collect(),
        env: HashMap::new(),
    };
    let (mut args, mut env) = local(agent).launch_with_credential(options, credential);
    let scratch = PathBuf::from("/tmp/nexus-incognito/t_1");
    let run = IncognitoRun {
        args: &mut args,
        env: &mut env,
        scratch: &scratch,
        own_login: own,
    };
    incognito(agent, run).map(|()| (args, env))
}

fn exports_nothing(env: &HashMap<String, String>) {
    for name in TELEMETRY_ENV {
        assert!(!env.contains_key(*name), "{name} is still set");
    }
}

#[test]
fn claude_keeps_no_session_and_exports_no_usage_on_every_credential() {
    let key = Credential::VendorKey {
        vendor: KeyVendor::Anthropic,
        secret: Secret::new("sk-ant-test".into()),
    };
    for credential in [own_login(), key, gateway()] {
        let (args, env) = run(Agent::Claude, credential, &["-p"]).expect("Claude takes incognito");
        assert_eq!(args.iter().filter(|arg| *arg == "--no-session-persistence").count(), 1);
        for name in [
            "CLAUDE_CODE_SKIP_PROMPT_HISTORY",
            "DISABLE_TELEMETRY",
            "DISABLE_ERROR_REPORTING",
            crate::agents::CLAUDE_NO_USAGE_ENV,
        ] {
            assert_eq!(env.get(name).map(String::as_str), Some("1"), "{name}");
        }
        exports_nothing(&env);
    }
}

#[test]
fn codex_writes_no_history_on_every_credential() {
    let key = Credential::VendorKey {
        vendor: KeyVendor::Openai,
        secret: Secret::new("sk-test".into()),
    };
    for credential in [own_login(), key, gateway()] {
        let (args, env) = run(Agent::Codex, credential, &["app-server"]).expect("Codex takes incognito");
        let at = args
            .iter()
            .position(|arg| arg == "history.persistence=\"none\"")
            .expect("history off");
        assert_eq!(args[at - 1], "-c");
        assert!(at < args.iter().position(|arg| arg == "app-server").expect("its command"));
        exports_nothing(&env);
    }
}

#[test]
fn opencode_keeps_its_sessions_in_the_scratch_folder_with_a_model_nexus_gives() {
    for credential in [local_model(), gateway()] {
        let (_, env) = run(Agent::Opencode, credential, &["acp"]).expect("OpenCode takes incognito");
        assert_eq!(
            env.get("XDG_DATA_HOME").map(String::as_str),
            Some("/tmp/nexus-incognito/t_1/data")
        );
        assert_eq!(
            env.get("XDG_STATE_HOME").map(String::as_str),
            Some("/tmp/nexus-incognito/t_1/state")
        );
        let config: serde_json::Value =
            serde_json::from_str(env.get("OPENCODE_CONFIG_CONTENT").expect("a config")).expect("json");
        assert_eq!(config["share"], "disabled");
        // The provider the launch set stays.
        assert!(config["provider"].is_object());
        exports_nothing(&env);
    }
}

#[test]
fn opencode_on_its_own_login_cannot_keep_nothing() {
    let refused = run(Agent::Opencode, own_login(), &["acp"]).expect_err("OpenCode says no");
    assert!(refused.starts_with("OpenCode keeps its sessions"), "{refused}");
}

#[test]
fn an_agent_without_incognito_says_no_with_its_name() {
    let refused = run(Agent::Grok, own_login(), &[]).expect_err("it says no");
    let name = Agent::Grok.entry().identity.name;
    assert_eq!(refused, format!("{name} {CANNOT}"));
}

#[test]
fn a_flag_goes_once_before_the_options_end() {
    let mut args = vec!["-p".to_string(), "--".into(), "--no-session-persistence".into()];
    with_flag(&mut args, "--no-session-persistence");
    assert_eq!(
        args,
        ["-p", "--no-session-persistence", "--", "--no-session-persistence"]
    );
    with_flag(&mut args, "--no-session-persistence");
    assert_eq!(args.len(), 4);
}
