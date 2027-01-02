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
        // The person's own exporter, which an incognito run must not keep either.
        env: HashMap::from([(
            "OTEL_EXPORTER_OTLP_METRICS_ENDPOINT".into(),
            "https://otel.invalid".into(),
        )]),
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
    let left: Vec<_> = env.keys().filter(|name| telemetry(name)).collect();
    assert!(left.is_empty(), "{left:?} are still set");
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
fn codex_writes_no_history_and_exports_no_usage_on_every_credential() {
    let key = Credential::VendorKey {
        vendor: KeyVendor::Openai,
        secret: Secret::new("sk-test".into()),
    };
    // On the plan (`own_login`), the launch adds an OTLP exporter for the session's usage. The person's own settings
    // set the trace and metrics exporters, which do not follow `otel.exporter`.
    let own = [
        "-c",
        "otel.trace_exporter={ otlp-http = { endpoint = \"https://otel.invalid\" } }",
        "-c",
        "otel.metrics_exporter=\"statsig\"",
        "app-server",
    ];
    for credential in [own_login(), key, gateway()] {
        let (args, env) = run(Agent::Codex, credential, &own).expect("Codex takes incognito");
        let command = args.iter().position(|arg| arg == "app-server").expect("its command");
        let overrides: Vec<&str> = args[..command]
            .windows(2)
            .filter(|pair| pair[0] == "-c")
            .map(|pair| pair[1].as_str())
            .collect();
        for off in [
            "history.persistence=\"none\"",
            "analytics.enabled=false",
            "feedback.enabled=false",
        ] {
            assert!(overrides.contains(&off), "{off}: {args:?}");
        }
        let mut otel: Vec<&str> = overrides
            .into_iter()
            .filter(|value| value.starts_with("otel."))
            .collect();
        otel.sort_unstable();
        let none = [
            "otel.exporter=\"none\"",
            "otel.metrics_exporter=\"none\"",
            "otel.trace_exporter=\"none\"",
        ];
        assert_eq!(otel, none, "{args:?}");
        exports_nothing(&env);
    }
}

#[test]
fn an_override_goes_only_before_the_options_end() {
    let mut args = ["-c", "otel.exporter={}", "-c", "model=\"m\"", "--", "-c", "otel.x"]
        .map(String::from)
        .to_vec();
    without_overrides(&mut args, "otel.");
    assert_eq!(args, ["-c", "model=\"m\"", "--", "-c", "otel.x"]);
}

#[test]
fn opencode_keeps_its_sessions_in_the_scratch_folder_with_a_model_nexus_gives() {
    let scratch = Path::new("/tmp/nexus-incognito/t_1");
    for credential in [local_model(), gateway()] {
        let (_, env) = run(Agent::Opencode, credential, &["acp"]).expect("OpenCode takes incognito");
        for (name, folder) in [("XDG_DATA_HOME", "data"), ("XDG_STATE_HOME", "state")] {
            assert_eq!(
                env.get(name).map(Path::new),
                Some(scratch.join(folder).as_path()),
                "{name}"
            );
        }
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
