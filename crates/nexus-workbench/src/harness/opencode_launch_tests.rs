use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::super::acp_http::HttpCache;
use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

struct Install {
    root: PathBuf,
    spawn: Spawn,
}

impl Install {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("nexus-opencode-probe-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).expect("fixture folder");
        let program = root.join("opencode");
        crate::process::write_fake_script(
            &program,
            r#"#!/bin/sh
IFS= read -r request || exit 1
case "$request" in *'"method":"initialize"'*) ;; *) exit 1 ;; esac
printf '.\n' >> calls
if [ -f slow ]; then
    IFS= read -r ignored
    exit 1
fi
if [ -f unsupported ]; then http=false; else http=true; fi
printf '{"jsonrpc":"2.0","id":1,"result":{"agentCapabilities":{"mcpCapabilities":{"http":%s}}}}\n' "$http"
"#,
        );
        let spawn = Spawn {
            cwd: root.clone(),
            program,
            args: vec!["acp".into()],
            env: HashMap::new(),
        };
        Self { root, spawn }
    }

    fn calls(&self) -> usize {
        fs::read_to_string(self.root.join("calls"))
            .unwrap_or_default()
            .lines()
            .count()
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const DEADLINE: Duration = Duration::from_secs(5);

#[tokio::test]
async fn a_second_start_uses_the_resolved_binarys_cached_capability() {
    let install = Install::new();
    let cache = HttpCache::default();
    let available = cache
        .check(crate::event::SessionAgent::Opencode, &install.spawn, DEADLINE)
        .await
        .expect("sandbox preparation")
        .expect("HTTP support");
    let mut alias = install.spawn.clone();
    alias.program = install.root.join("opencode-link");
    symlink(&install.spawn.program, &alias.program).expect("link to the same install");

    assert!(
        cache
            .check(crate::event::SessionAgent::Opencode, &alias, DEADLINE)
            .await
            .expect("sandbox preparation")
            .is_some()
    );
    assert_eq!(install.calls(), 1);
    assert!(available.supported);
    available.stale.store(true, Ordering::Relaxed);
    assert!(
        cache
            .check(crate::event::SessionAgent::Opencode, &alias, DEADLINE)
            .await
            .expect("sandbox preparation")
            .expect("refreshed capability")
            .supported
    );
    assert_eq!(install.calls(), 2);
}

#[tokio::test]
async fn an_updated_binary_probes_again_even_when_its_size_is_unchanged() {
    let install = Install::new();
    let cache = HttpCache::default();
    fs::write(install.root.join("unsupported"), "").expect("older agent setting");
    for _ in 0..2 {
        assert!(
            !cache
                .check(crate::event::SessionAgent::Opencode, &install.spawn, DEADLINE)
                .await
                .expect("sandbox preparation")
                .expect("confirmed capability")
                .supported
        );
    }
    assert_eq!(install.calls(), 1);

    {
        let file = fs::File::open(&install.spawn.program).expect("fixture program");
        let modified = file.metadata().expect("fixture metadata").modified().expect("mtime");
        file.set_modified(modified - Duration::from_secs(60))
            .expect("changed mtime");
    }
    fs::remove_file(install.root.join("unsupported")).expect("upgraded agent setting");
    assert!(
        cache
            .check(crate::event::SessionAgent::Opencode, &install.spawn, DEADLINE)
            .await
            .expect("sandbox preparation")
            .is_some()
    );
    assert_eq!(install.calls(), 2);
}

#[tokio::test]
async fn a_timeout_or_spawn_failure_does_not_cache_a_negative() {
    let install = Install::new();
    let cache = HttpCache::default();
    fs::set_permissions(&install.spawn.program, fs::Permissions::from_mode(0o644)).expect("disable exec");
    assert!(
        cache
            .check(crate::event::SessionAgent::Opencode, &install.spawn, DEADLINE)
            .await
            .expect("sandbox preparation")
            .is_none()
    );
    fs::set_permissions(&install.spawn.program, fs::Permissions::from_mode(0o755)).expect("enable exec");
    fs::write(install.root.join("slow"), "").expect("slow agent setting");
    assert!(
        cache
            .check(
                crate::event::SessionAgent::Opencode,
                &install.spawn,
                Duration::from_millis(250)
            )
            .await
            .expect("sandbox preparation")
            .is_none()
    );
    fs::remove_file(install.root.join("slow")).expect("agent ready");

    assert!(
        cache
            .check(crate::event::SessionAgent::Opencode, &install.spawn, DEADLINE)
            .await
            .expect("sandbox preparation")
            .is_some()
    );
    assert!(
        cache
            .check(crate::event::SessionAgent::Opencode, &install.spawn, DEADLINE)
            .await
            .expect("sandbox preparation")
            .is_some()
    );
}

#[test]
fn the_probe_strips_the_launchs_credentials_and_fence() {
    let mut install = Install::new();
    let secrets = [
        CONFIG_VAR,
        nexus_local_agents::agents::OPENCODE_KEY_ENV,
        nexus_client::fence::SESSION_VAR,
        nexus_client::fence::TOKEN_VAR,
        crate::orchestra::TOKEN_VAR,
        crate::mcp_servers::APP_TOKEN_VAR,
        crate::mcp_servers::LAUNCH_TOKEN_VAR,
        "NEXUS_API_KEY",
        "NEXUS_CONFIG",
        "NEXUS_BROWSER_TOKEN",
        "OTEL_EXPORTER_OTLP_LOGS_HEADERS",
    ];
    install
        .spawn
        .env
        .extend(secrets.map(|key| (key.to_owned(), "fixture".into())));
    install.spawn.env.insert("PATH".into(), "/bin".into());
    let env = probe_spawn(&install.spawn).env;
    assert!(secrets.iter().all(|key| !env.contains_key(*key)));
    assert_eq!(env.get("PATH").map(String::as_str), Some("/bin"));
    assert_eq!(
        env.get("OPENCODE_DISABLE_PROJECT_CONFIG").map(String::as_str),
        Some("1")
    );
}

#[test]
fn app_config_checks_legacy_user_config_and_explains_unsafe_config_names() {
    let mut install = Install::new();
    let home = install.root.join("home");
    let system = install.root.join("system");
    let user = home.join(".config/opencode");
    fs::create_dir_all(&user).expect("fixture user config");
    fs::create_dir(&system).expect("fixture system config");
    let roots = crate::opencode_config::Roots {
        system: Some(system),
        project_boundary: Some(install.root.clone()),
    };
    install.spawn.env.insert("HOME".into(), home.display().to_string());
    let legacy = user.join("config.json");
    let cases = [
        (r#"{"mcp":{"nexus_app_terminal":{}}}"#, "Rename nexus_app_terminal"),
        (r#"{"mcp":{"{env:SERVER}":{}}}"#, "uses a variable or file reference"),
        ("{", "is not valid JSON"),
    ];
    for (contents, expected) in cases {
        fs::write(&legacy, contents).expect("fixture config");
        let notice = check_app_config(&install.spawn, &roots).expect_err("app tools withheld");
        assert!(notice.contains(expected), "{notice}");
        assert!(notice.contains(&legacy.display().to_string()), "{notice}");
    }
    fs::remove_file(&legacy).expect("replace config with unreadable fixture");
    fs::create_dir(&legacy).expect("not a file");
    let notice = check_app_config(&install.spawn, &roots).expect_err("app tools withheld");
    assert!(notice.contains("could not read"), "{notice}");
    assert!(notice.contains(&legacy.display().to_string()), "{notice}");

    fs::remove_dir(&legacy).expect("remove the user config fixture");
    fs::write(install.root.join("config.json"), "{").expect("unrelated project config");
    assert!(check_app_config(&install.spawn, &roots).is_ok());
}
