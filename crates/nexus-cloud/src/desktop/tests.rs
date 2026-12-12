use super::*;

#[test]
fn times_parse_as_unix_ms() {
    assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_time("2026-11-01T12:00:00Z"), Some(1_793_534_400_000));
    assert_eq!(parse_time("2026-11-01T13:00:00+01:00"), Some(1_793_534_400_000));
    assert_eq!(parse_time("2026-11-01T12:00:00.250Z"), Some(1_793_534_400_250));
    assert_eq!(parse_time("1793534400250"), Some(1_793_534_400_250));
    assert_eq!(parse_time(""), None);
    assert_eq!(parse_time("yesterday"), None);
}

/// An app started from the Dock has no Homebrew folder on `PATH`: its `gh` is found in a usual install folder, and
/// plain `gh` (looked up on `PATH`) is what is left when no folder has one.
#[cfg(unix)]
#[test]
fn local_gh_is_found_in_a_usual_install_folder() {
    let root = std::env::temp_dir().join(format!("nexus-local-gh-{}", uuid::Uuid::new_v4().simple()));
    let (empty, brew) = (root.join("empty"), root.join("brew"));
    for dir in [&empty, &brew] {
        std::fs::create_dir_all(dir).expect("scratch folder");
    }
    // A stand-in `gh` in the second folder only.
    nexus_workbench::process::write_fake_script(&brew.join("gh"), "#!/bin/sh\necho gho_token\n");
    assert_eq!(local_gh(&[empty.clone(), brew.clone()]), brew.join("gh"));
    assert_eq!(local_gh(std::slice::from_ref(&empty)), PathBuf::from("gh"));
    assert_eq!(local_gh(&[]), PathBuf::from("gh"));
    std::fs::remove_dir_all(&root).expect("clean up");
}

#[test]
fn ports_skip_ssh_boat_and_the_host() {
    let ss = "LISTEN 0 128 0.0.0.0:22 0.0.0.0:* users:((\"sshd\",pid=1,fd=3))\n\
              LISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:((\"node\",pid=42,fd=20))\n\
              LISTEN 0 511 [::1]:3000 [::]:*\n\
              LISTEN 0 50 *:6080 *:*\n\
              LISTEN 0 50 *:47990 *:*\n\
              LISTEN 0 5 127.0.0.1:41000 0.0.0.0:* users:((\"nexus-host\",pid=7,fd=9))\n\
              LISTEN 0 5 [::]:8000 [::]:* users:((\"python3\",pid=8,fd=3))\n\
              garbage\n";
    assert_eq!(
        parse_ports(ss, Some(41000)),
        vec![
            CloudPort {
                port: 3000,
                process: Some("node".into())
            },
            CloudPort {
                port: 8000,
                process: Some("python3".into())
            },
        ]
    );
}

#[test]
fn repos_newest_push_first() {
    let tsv = "acme/old\thttps://github.com/acme/old\tfalse\t2025-01-01T00:00:00Z\n\
               me/new\thttps://github.com/me/new\ttrue\t2026-10-31T00:00:00Z\n\
               me/never\thttps://github.com/me/never\tfalse\t\n\
               me/new\thttps://github.com/me/new\ttrue\t2026-10-31T00:00:00Z\n";
    let repos = parse_repos(tsv);
    let names: Vec<&str> = repos.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["me/new", "acme/old", "me/never"]);
    assert!(repos[0].private && !repos[1].private);
    assert_eq!(repos[2].pushed_at, None);
}

#[test]
fn reads_the_device_code() {
    assert_eq!(
        parse_device_code("! First copy your one-time code: 36CF-5606"),
        (Some("36CF-5606".into()), None)
    );
    assert_eq!(
        parse_device_code("Open this URL to continue in your web browser: https://github.com/login/device"),
        (None, Some("https://github.com/login/device".into()))
    );
    assert_eq!(
        parse_device_code("- Press Enter to open https://github.com/login/device in your browser..."),
        (None, Some("https://github.com/login/device".into()))
    );
}

/// The machine gets the Claude token kept here and nothing else: no ChatGPT sign-in ever goes.
#[test]
fn agent_env_holds_only_the_claude_plan() {
    assert_eq!(
        agent_env(Some(" sk-ant-oat01-a \n".into())).as_deref(),
        Some("CLAUDE_CODE_OAUTH_TOKEN=sk-ant-oat01-a\n")
    );
    assert_eq!(agent_env(None), None);
}

#[test]
fn the_browser_config_is_claudes_mcp_format() {
    let config: Value = serde_json::from_str(&playwright_config()).unwrap_or_default();
    let args = config["mcpServers"]["browser"]["args"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(config["mcpServers"]["browser"]["command"], "npx");
    assert!(args.contains(&json!(PLAYWRIGHT_MCP)));
    assert!(args.contains(&json!("chrome")) && args.contains(&json!("--headless")));
    // In the session's own folder, so the reply can show what the browser saved.
    let at = args
        .iter()
        .position(|a| a == "--output-dir")
        .unwrap_or_else(|| panic!("no --output-dir"));
    assert_eq!(args.get(at + 1), Some(&json!(".nexus/artifacts")));
}

#[test]
fn the_agent_is_told_where_it_runs_in_a_few_plain_lines() {
    let lines = AGENT_INSTRUCTIONS.lines().count();
    assert!(lines <= 15, "{lines} lines");
    for needed in [
        "cloud machine",
        "Playwright",
        "0.0.0.0",
        "port",
        "gh pr create",
        "secrets",
    ] {
        assert!(AGENT_INSTRUCTIONS.contains(needed), "no {needed:?}");
    }
    assert!(
        !AGENT_INSTRUCTIONS.contains("<!--"),
        "it would end the app's block early"
    );
}

#[test]
fn a_cloud_machine_serializes_as_the_contract_says() {
    let setting = CloudSetting {
        provider: "boat".into(),
        size: "large".into(),
        state: CloudState::Sleeping,
        sleeping_since: Some(5),
        session_id: Some("t_1".into()),
        title: Some("Fix the login".into()),
        stop_reason: Some("idle".into()),
        ..CloudSetting::default()
    };
    assert_eq!(
        serde_json::to_value(CloudInfo::from(&setting)).unwrap_or_default(),
        json!({ "provider": "boat", "size": "large", "state": "sleeping", "error": null, "sleepingSince": 5,
                "sessionId": "t_1", "title": "Fix the login", "queuedUntil": null, "stopReason": "idle" })
    );
    // The repository goes out only when this device knows it.
    let filed = CloudSetting {
        repo: Some("https://github.com/acme/nexus".into()),
        ..setting
    };
    assert_eq!(
        serde_json::to_value(CloudInfo::from(&filed)).unwrap_or_default()["repo"],
        json!("https://github.com/acme/nexus")
    );
    assert_eq!(
        serde_json::to_value(CloudState::Queued).unwrap_or_default(),
        json!("queued")
    );
    // A setting saved by an older app (with its stop key fields) still reads.
    let old: CloudSetting = serde_json::from_value(json!({ "provider": "boat", "size": "large", "key": "/k",
        "knownHosts": "/h", "state": "ready", "selfSleepMins": 30, "stopApi": "https://boat.dev/api/v1" }))
    .unwrap_or_default();
    assert_eq!(old.state, CloudState::Ready);
    assert_eq!(
        serde_json::to_value(CloudStep::Install).unwrap_or_default(),
        json!("install")
    );
    assert!(reserved_port(47984) && reserved_port(22) && !reserved_port(3000));
}

/// With the switch on, the machine's device sign-in keeps `gh`'s sign-in in a folder in memory, hands the token to
/// the app once and removes the folder: nothing lands in the machine's home, and git is not pointed at `gh`. Off, the
/// scripts are as before.
#[cfg(unix)]
#[test]
fn the_device_sign_in_keeps_no_github_token_on_disk_with_the_switch() {
    assert_eq!(gh_sign_in_scripts(false), (GH_LOGIN, GH_SETUP_GIT));
    let (login, after) = gh_sign_in_scripts(true);
    assert!(!login.contains("setup-git") && !after.contains("setup-git"));

    let root = std::env::temp_dir().join(format!("nexus-gh-memory-{}", uuid::Uuid::new_v4().simple()));
    let (home, memory, bin) = (root.join("home"), root.join("run"), root.join("bin"));
    for dir in [&home, &memory, &bin] {
        std::fs::create_dir_all(dir).expect("scratch folder");
    }
    // A stand-in `gh` that keeps its sign-in where GH_CONFIG_DIR says, as the real one does.
    nexus_workbench::process::write_fake_script(
        &bin.join("gh"),
        "#!/bin/sh\ncfg=\"${GH_CONFIG_DIR:-$HOME/.config/gh}\"\ncase \"$1 $2\" in\n\
         \"auth login\") mkdir -p \"$cfg\" && echo gho_device > \"$cfg/hosts.yml\" && echo '! First copy your one-time code: AB12-CD34' ;;\n\
         \"auth token\") cat \"$cfg/hosts.yml\" ;;\n\
         \"api user\") echo ada ;;\n\
         esac\n",
    );
    let run = |script: &str| {
        let out = nexus_workbench::process::command("sh")
            .args(["-c", script])
            .env("HOME", &home)
            .env("XDG_RUNTIME_DIR", &memory)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .output()
            .expect("sh runs");
        (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string())
    };
    let (ok, said) = run(login);
    assert!(ok, "{said}");
    assert_eq!(
        parse_device_code(said.lines().next().unwrap_or_default()).0.as_deref(),
        Some("AB12-CD34")
    );
    assert!(
        memory.join("nexus-gh-sign-in/hosts.yml").is_file(),
        "held in memory until the app reads it"
    );
    let (ok, said) = run(after);
    assert!(ok);
    let fields = parse(&said);
    assert_eq!(fields.get("token").map(String::as_str), Some("gho_device"));
    assert_eq!(fields.get("user").map(String::as_str), Some("ada"));
    assert!(!memory.join("nexus-gh-sign-in").exists(), "gone once read");
    assert!(!home.join(".config/gh").exists(), "nothing in the machine's home");
    std::fs::remove_dir_all(&root).expect("clean up");
}

/// This crate's GitHub and account tests: the app around the cloud machines with settings in memory, a memory
/// keychain and a sign-in to the fake Gateway, and no machine.
mod github_connection {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use futures::future::BoxFuture;
    use nexus_client::{Client, ClientOptions};
    use nexus_desktop_core::settings::Settings;
    use nexus_remote::client::Pushed;
    use nexus_remote::install::{Fetch, Installer, Source};
    use nexus_remote::machine::{Opened, Sink};
    use nexus_remote::ssh::Target;
    use serde_json::{Value, json};

    use crate::fake_gateway::{FakeGateway, GatewayCall, GatewayConfig};
    use crate::link::Provision;

    use super::*;

    const TOKEN: &str = "nxd_test";

    struct TestEnv {
        settings: Mutex<Settings>,
        vault: Vault,
        gateway: Mutex<Option<Client>>,
        events: Mutex<Vec<String>>,
        data: PathBuf,
    }

    impl CloudEnv for TestEnv {
        fn settings(&self) -> Settings {
            self.settings.lock().map(|s| s.clone()).unwrap_or_default()
        }

        fn update_settings(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<(), String> {
            let mut settings = self.settings.lock().map_err(|e| e.to_string())?;
            change(&mut settings);
            Ok(())
        }

        fn vault(&self) -> Vault {
            self.vault.clone()
        }

        fn gateway(&self) -> Option<Client> {
            self.gateway.lock().ok().and_then(|g| g.clone())
        }

        fn emit(&self, event: &str, _payload: Value) {
            if let Ok(mut events) = self.events.lock() {
                events.push(event.to_string());
            }
        }

        fn sink(&self, _machine: &str) -> Arc<dyn Sink> {
            Arc::new(NoSink)
        }

        fn source(&self) -> Source {
            Source::Local {
                path: self.data.join("unused"),
            }
        }

        fn fetch(&self) -> Option<Fetch> {
            None
        }

        fn data_dir(&self) -> PathBuf {
            self.data.clone()
        }

        /// No machine is ever reached: these tests read Gateway only.
        fn provision<'a>(
            &'a self,
            _target: &'a Target,
            _setup: &'a Provision,
        ) -> BoxFuture<'a, Result<HashMap<String, String>, crate::Error>> {
            Box::pin(async { Ok(HashMap::new()) })
        }

        fn open_host(&self, _installer: Installer) -> BoxFuture<'static, Result<Opened, String>> {
            Box::pin(async { Err("no machine in these tests".into()) })
        }
    }

    struct NoSink;

    impl Sink for NoSink {
        fn push(&self, _push: &Pushed) {}
        fn status(&self, _status: &Status) {}
    }

    /// The fake Gateway on its own: its boat is never called, since these tests start no machine.
    async fn fake() -> FakeGateway {
        FakeGateway::start(GatewayConfig {
            tokens: vec![TOKEN.into()],
            boat_url: "http://127.0.0.1:1".into(),
            boat_key: "boat_fake".into(),
            capacity: None,
        })
        .await
        .expect("the fake Gateway")
    }

    /// The app around the fake Gateway, signed in as the person.
    async fn cloud(gateway: &FakeGateway) -> (Arc<TestEnv>, Cloud) {
        let mut options = ClientOptions::new(&gateway.url());
        options.api_key = Some(TOKEN.into());
        let env = Arc::new(TestEnv {
            settings: Mutex::new(Settings::default()),
            vault: Vault::Memory(Default::default()),
            gateway: Mutex::new(Some(Client::new(options))),
            events: Mutex::new(Vec::new()),
            data: std::env::temp_dir(),
        });
        let cloud = Cloud::new(env.clone(), Options::default());
        (env, cloud)
    }

    /// A GitHub token kept on this computer, for the sign-in now: the keychain entry and settings' tag of it.
    fn keep_token(env: &TestEnv) {
        let client = env.gateway().expect("signed in");
        env.vault.set(GITHUB_ACCOUNT, "gho_local").expect("the memory vault");
        env.update_settings(&mut |settings| {
            settings.cloud = Some(CloudAccountSetting {
                owner: Some(owner_tag(&client)),
                github_user: Some("me".into()),
                github_saved_at: Some(1),
                ..CloudAccountSetting::default()
            });
        })
        .expect("settings");
    }

    fn calls_to(gateway: &FakeGateway, path: &str) -> Vec<GatewayCall> {
        gateway.calls().into_iter().filter(|call| call.path == path).collect()
    }

    #[tokio::test]
    async fn lists_the_persons_repositories_from_the_github_connection_two_pages() {
        let gateway = fake().await;
        gateway.set_own_repositories(vec![
            vec![
                json!({ "fullName": "acme/web", "url": "https://github.com/acme/web", "private": true,
                "pushedAt": "2026-11-01T12:00:00Z" }),
            ],
            vec![
                json!({ "fullName": "ada/notes", "url": "https://github.com/ada/notes", "private": false,
                "pushedAt": null }),
            ],
        ]);
        let (_env, cloud) = cloud(&gateway).await;
        let repos = cloud.repos(None).await.expect("the repositories");
        assert_eq!(
            repos.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["acme/web", "ada/notes"]
        );
        assert!(repos[0].private && !repos[1].private);
        assert_eq!(repos[0].pushed_at, parse_time("2026-11-01T12:00:00Z"));
        assert_eq!(repos[1].pushed_at, None);
        assert_eq!(repos[0].url, "https://github.com/acme/web");
        // The second page was asked for with the first one's cursor, and no page after the last.
        let pages: Vec<String> = calls_to(&gateway, "/connections/github/repositories")
            .into_iter()
            .map(|call| call.query)
            .collect();
        assert_eq!(pages, ["", "cursor=1"]);
    }

    #[tokio::test]
    async fn a_sign_in_without_a_connection_lists_them_the_old_way() {
        let gateway = fake().await;
        // The route's state at start: no own live `github` connection, 409.
        let (_env, cloud) = cloud(&gateway).await;
        // Nothing kept here and no machine to ask: today's path ends at the GitHub step.
        assert_eq!(cloud.repos(None).await, Err(GITHUB_NOT_CONNECTED.to_string()));
    }

    #[tokio::test]
    async fn an_older_gateway_lists_them_the_old_way() {
        let gateway = fake().await;
        gateway.set_own_repositories_missing();
        let (_env, cloud) = cloud(&gateway).await;
        assert_eq!(cloud.repos(None).await, Err(GITHUB_NOT_CONNECTED.to_string()));
    }

    #[tokio::test]
    async fn github_failing_for_every_account_is_an_error_not_a_fallback() {
        let gateway = fake().await;
        gateway.set_own_repositories_unavailable();
        let (_env, cloud) = cloud(&gateway).await;
        let error = cloud.repos(None).await.expect_err("no list");
        assert!(error.contains("GitHub"), "{error}");
    }

    #[tokio::test]
    async fn a_persons_own_github_connection_counts_as_connected() {
        let gateway = fake().await;
        gateway.set_connections(vec![
            json!({ "connector": "github", "scope": "org", "account": "org-1", "name": "acme",
                "status": "active" }),
            json!({ "connector": "github", "scope": "user", "account": "a1", "name": "ada", "status": "active" }),
        ]);
        let (_env, cloud) = cloud(&gateway).await;
        let account = cloud.account().await;
        assert!(account.github.connected, "the connection alone connects it");
        assert_eq!(
            account.github.user.as_deref(),
            Some("ada"),
            "not the organization's account"
        );
        assert_eq!(account.github.via.as_deref(), Some("connector"));
        assert_eq!(account.github.saved_at, None);
        assert_eq!(
            calls_to(&gateway, "/connections").len(),
            1,
            "read at account() time, through the one connections route"
        );
    }

    #[tokio::test]
    async fn the_organizations_github_account_is_not_a_connection() {
        let gateway = fake().await;
        gateway.set_connections(vec![
            json!({ "connector": "github", "scope": "org", "account": "org-1", "name": "acme",
                "status": "active" }),
            json!({ "connector": "github", "scope": "user", "account": "a1", "name": "ada",
                "status": "needs_reconnect" }),
        ]);
        let (_env, cloud) = cloud(&gateway).await;
        let account = cloud.account().await;
        assert!(!account.github.connected);
        assert_eq!(account.github.via, None);
        assert_eq!(account.github.user, None);
    }

    #[tokio::test]
    async fn a_token_kept_here_is_the_local_github_and_wins_over_the_connection() {
        let gateway = fake().await;
        gateway.set_connections(vec![
            json!({ "connector": "github", "scope": "user", "account": "a1", "name": "ada", "status": "active" }),
        ]);
        let (env, cloud) = cloud(&gateway).await;
        keep_token(&env);
        let account = cloud.account().await;
        assert!(account.github.connected);
        assert_eq!(account.github.via.as_deref(), Some("local"));
        assert_eq!(account.github.user.as_deref(), Some("me"));
        assert_eq!(account.github.saved_at, Some(1));
    }

    #[tokio::test]
    async fn a_failed_connections_read_keeps_the_last_answer() {
        let gateway = fake().await;
        gateway.set_connections(vec![
            json!({ "connector": "github", "scope": "user", "account": "a1", "name": "ada", "status": "active" }),
        ]);
        let (_env, cloud) = cloud(&gateway).await;
        assert!(cloud.account().await.github.connected);
        gateway.refuse(Some((503, "provider_down")));
        let account = cloud.account().await;
        assert!(account.github.connected, "the last answer stays");
        assert_eq!(account.github.user.as_deref(), Some("ada"));
    }

    /// The person's own GitHub token is the only one a start sends: without one kept here, Gateway lists the
    /// repositories through the connection instead, and no token of the person's goes to the machine from here.
    #[tokio::test]
    async fn a_start_sends_no_github_token_kept_nowhere() {
        let gateway = fake().await;
        let (env, cloud) = cloud(&gateway).await;
        // A project start: the fake refuses it before any machine, so only the call itself is read here.
        let start = start();
        let _ = cloud.start_session(&start).await;
        let sent = calls_to(&gateway, "/sessions").into_iter().next().expect("a start");
        assert_eq!(sent.github_token, None);
        keep_token(&env);
        let _ = cloud.start_session(&start).await;
        let sent = calls_to(&gateway, "/sessions")
            .into_iter()
            .nth(1)
            .expect("another start");
        assert_eq!(sent.github_token.as_deref(), Some("gho_local"));
    }

    /// A project start Gateway refuses before any machine (the fake has no projects): only the call itself is read
    /// here.
    fn start() -> sessions::SessionStart {
        sessions::SessionStart {
            target: sessions::Target::Project("prj_abcdefabcdef".into()),
            agent: "claude".into(),
            model: None,
            permission_mode: "plan".into(),
            effort: None,
            prompt: "Fix the login".into(),
            title: "Fix the login".into(),
            key: "req-1".into(),
            payer: "nexus",
        }
    }

    /// The connector's own rows: a `github` row that is the person's, and one that is another connector's.
    #[test]
    fn reads_the_persons_own_live_github_connection() {
        use nexus_client::connectors::{Connection, Connections};
        let row = |connector: &str, scope: &str, status: &str| Connection {
            connector: Some(connector.into()),
            scope: Some(scope.into()),
            status: Some(status.into()),
            name: Some("ada".into()),
            ..Connection::default()
        };
        let connections = |rows: Vec<Connection>| Connections { connections: rows };
        assert_eq!(
            own_github(&connections(vec![row("github", "user", "active")]))
                .and_then(|c| c.name)
                .as_deref(),
            Some("ada")
        );
        for rows in [
            vec![row("github", "org", "active")],
            vec![row("github", "user", "needs_reconnect")],
            vec![row("linear", "user", "active")],
            vec![],
        ] {
            assert_eq!(own_github(&connections(rows)), None);
        }
    }

    #[test]
    fn only_a_missing_connection_or_route_falls_back() {
        use crate::Error;
        let api = |status: u16, code: &str| Error::Api {
            status,
            code: code.into(),
            message: String::new(),
        };
        assert!(no_github_connection(&api(409, "github_connection_required")));
        assert!(no_github_connection(&Error::NotFound));
        assert!(!no_github_connection(&api(502, "github_unavailable")));
        assert!(!no_github_connection(&api(409, "snapshot_data_expired")));
        assert!(!no_github_connection(&Error::Network("reset".into())));
    }

    #[test]
    fn the_accounts_github_step_names_where_it_connects() {
        use nexus_client::connectors::Connection;
        let connection = Connection {
            name: Some("ada".into()),
            ..Connection::default()
        };
        assert_eq!(
            github_account(false, None, None, None),
            GithubAccount {
                connected: false,
                user: None,
                saved_at: None,
                via: None,
            }
        );
        let connector = github_account(false, None, None, Some(&connection));
        assert_eq!(
            (connector.connected, connector.user.as_deref(), connector.via.as_deref()),
            (true, Some("ada"), Some("connector"))
        );
        let local = github_account(true, Some("me".into()), Some(7), Some(&connection));
        assert_eq!(
            (
                local.connected,
                local.user.as_deref(),
                local.saved_at,
                local.via.as_deref()
            ),
            (true, Some("me"), Some(7), Some("local"))
        );
        assert_eq!(
            serde_json::to_value(&local).unwrap_or_default()["via"],
            json!("local"),
            "the screens read the same field"
        );
    }
}
