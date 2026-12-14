use super::*;
use serde_json::json;

fn request() -> serde_json::Value {
    let command = if cfg!(windows) {
        r"C:\bin\agent.exe"
    } else {
        "/opt/agent"
    };
    json!({"version":1,"name":"One","protocol":"acp","command":command})
}

#[test]
fn portable_boundary_is_closed_and_redacts_values() {
    assert!(Profile::parse(r#"[1,"One","acp","/opt/agent",[],[],[]]"#).is_err());
    let base = request();
    for extra in [
        json!({"version":2}),
        json!({"protocol":"http"}),
        json!({"name":""}),
        json!({"args":["$(private-value)"]}),
        json!({"args":["x; echo private-value"]}),
        json!({"env":{"X":"private-value"}}),
        json!({"env":[{"name":"private-value"}]}),
        json!({"nexusTools":[{"terminal":null}]}),
        json!({"nexusTools":["private-value"]}),
        json!({"nexusTools":["app","app"]}),
        json!({"id":"private-value"}),
        json!({"approval":true}),
        json!({"scope":"project"}),
        json!({"usage":true}),
    ] {
        let mut value = base.clone();
        value
            .as_object_mut()
            .expect("fixture object")
            .extend(extra.as_object().expect("fixture object").clone());
        let error = Profile::parse(&value.to_string()).err().expect("must reject");
        assert!(!error.contains("private-value"));
    }
    let mut unknown = base.clone();
    unknown["hooks"] = json!("private-value");
    let error = Profile::parse(&unknown.to_string()).err().expect("unknown key");
    assert!(error.contains("hooks") && !error.contains("private-value"));
    assert!(Profile::parse(&base.to_string().replace("{", r#"{"version":1,"#)).is_err());
}

#[test]
fn environment_is_local_and_explicit() {
    let mut value = request();
    for key in [
        "PATH",
        "Ld_PRELOAD",
        "LD_AUDIT",
        "DYLD_INSERT_LIBRARIES",
        "node_options",
        "NODE_PATH",
        "PYTHONPATH",
        "BASH_ENV",
        "A=B",
        "1A",
        "",
    ] {
        value["env"] = json!([key]);
        assert!(Profile::parse(&value.to_string()).is_err());
    }
    value["env"] = json!(["MODE", "mode"]);
    assert!(Profile::parse(&value.to_string()).is_err());
    value["env"] = json!(["MODE"]);
    let parse = || Profile::parse(&value.to_string()).expect("valid profile fixture");
    assert!(LocalProfile::new(parse(), BTreeMap::new()).is_err());
    assert!(LocalProfile::new(parse(), BTreeMap::from([("OTHER".into(), "x".into())])).is_err());
    let local = LocalProfile::new(parse(), BTreeMap::from([("MODE".into(), "local-only".into())]))
        .expect("valid profile fixture");
    let exported = local.profile().portable_json();
    assert!(!exported.contains("local-only"));
    assert_eq!(
        Profile::parse(&exported)
            .expect("valid profile fixture")
            .environment_names(),
        &["MODE"]
    );
}

#[test]
fn ids_are_local_and_unique() {
    for id in [
        "claude",
        "codex",
        "grok",
        "opencode",
        "antigravity",
        "nexus",
        "local-invalid",
    ] {
        assert!(ProfileId::parse(id).is_none());
    }
    let id = ProfileId::generate();
    assert_eq!(ProfileId::parse(&id.to_string()), Some(id));
    let local = || {
        LocalProfile::new(
            Profile::parse(&request().to_string()).expect("valid profile fixture"),
            BTreeMap::new(),
        )
        .expect("valid profile fixture")
    };
    let mut profiles = Profiles::default();
    profiles.insert(id, local()).expect("unique profile");
    assert!(profiles.insert(id, local()).is_err());
}

#[test]
fn no_path_lookup_or_generic_launchers() {
    let mut value = request();
    for path in [
        "agent",
        "./agent",
        "../bin/agent",
        "/bin/bash",
        "/bin/sh",
        "/bin/env",
        "/bin/python3.12",
        "/bin/node",
        "/bin/npm",
        "/bin/npx",
        "/bin/uvx",
        "/bin/bunx",
        "/bin/pwsh.exe",
        "/bin/$AGENT",
        "/bin/agent --x; sh",
    ] {
        value["command"] = json!(path);
        assert!(Profile::parse(&value.to_string()).is_err());
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir()
                .canonicalize()
                .expect("temporary directory")
                .join(Uuid::new_v4().to_string());
            fs::create_dir(&dir).expect("fixture filesystem");
            for name in ["agent", "other", "bash"] {
                let file = dir.join(name);
                fs::write(&file, "fixture").expect("fixture filesystem");
                fs::set_permissions(file, fs::Permissions::from_mode(0o700)).expect("set fixture permissions");
            }
            Self(dir)
        }

        fn local(&self, command: &str, args: &str, mode: &str, tools: &[&str]) -> LocalProfile {
            let mut value = request();
            value["command"] = json!(self.0.join(command));
            value["args"] = json!([args]);
            value["env"] = json!(["MODE"]);
            value["nexusTools"] = json!({"enabled":true,"groups":tools});
            LocalProfile::new(
                Profile::parse(&value.to_string()).expect("valid profile fixture"),
                BTreeMap::from([("MODE".into(), mode.into())]),
            )
            .expect("valid profile fixture")
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("fixture filesystem");
        }
    }
    fn scope() -> LocalScope {
        LocalScope {
            installation: Uuid::new_v4(),
            user: Uuid::new_v4(),
        }
    }

    #[test]
    fn imported_tool_requests_need_local_approval() {
        let f = Fixture::new();
        let mut registry = Profiles::default();
        let owner = scope();
        for enabled in [false, true] {
            let mut value = request();
            value["command"] = json!(f.0.join("agent"));
            value["nexusTools"] = json!({"enabled":enabled,"groups":["terminal","app"]});
            let profile = Profile::parse(&value.to_string()).expect("valid import");
            let local = LocalProfile::new(profile, BTreeMap::new()).expect("no environment");
            let reviewed = local.review().expect("review");
            let id = ProfileId::generate();
            registry.insert(id, local).expect("insert");
            assert!(registry.authorized(id, owner).is_none());
            registry.approve(id, owner, reviewed).expect("approve");
            let launch = registry.authorized(id, owner).expect("approved");
            let expected = if enabled {
                BTreeSet::from([ToolGroup::Terminal, ToolGroup::App])
            } else {
                BTreeSet::new()
            };
            assert_eq!(launch.tools, expected);
        }
    }

    #[test]
    fn review_matches_every_launch_setting() {
        let f = Fixture::new();
        let mut registry = Profiles::default();
        let id = ProfileId::generate();
        let owner = scope();
        let original = || f.local("agent", "one argument", "a", &[]);
        registry.insert(id, original()).expect("unique profile");
        for replacement in [
            f.local("other", "one argument", "a", &[]),
            f.local("agent", "two", "a", &[]),
            f.local("agent", "one argument", "b", &[]),
            f.local("agent", "one argument", "a", &["terminal"]),
        ] {
            let stale = original().review().expect("review executable");
            registry
                .approve(id, owner, original().review().expect("review executable"))
                .expect("review executable");
            let launch = registry.authorized(id, owner).expect("approved profile");
            assert_eq!(launch.args, ["one argument"]);
            assert_eq!(launch.environment["MODE"], "a");
            assert!(launch.tools.is_empty());
            registry.edit(id, replacement).expect("edit profile");
            assert!(registry.authorized(id, owner).is_none());
            assert!(registry.approve(id, owner, stale).is_err());
            registry.edit(id, original()).expect("edit profile");
        }
        for wrong in [
            LocalScope {
                user: Uuid::new_v4(),
                ..owner
            },
            LocalScope {
                installation: Uuid::new_v4(),
                ..owner
            },
        ] {
            registry
                .approve(id, owner, original().review().expect("review executable"))
                .expect("review executable");
            assert!(registry.authorized(id, wrong).is_none());
        }
        registry
            .approve(id, owner, original().review().expect("review executable"))
            .expect("review executable");
        registry.revoke(id);
        assert!(registry.authorized(id, owner).is_none());
    }

    #[test]
    fn rename_keeps_identity_and_absolute_path_ignores_shadow() {
        let f = Fixture::new();
        let shadow = Fixture::new();
        let mut registry = Profiles::default();
        let id = ProfileId::generate();
        let original = f.local("agent", "--acp", "a", &[]);
        let mut value: serde_json::Value =
            serde_json::from_str(&original.profile().portable_json()).expect("portable JSON");
        value["name"] = json!("Renamed");
        registry.insert(id, original).expect("unique profile");
        let renamed = LocalProfile::new(
            Profile::parse(&value.to_string()).expect("valid profile fixture"),
            BTreeMap::from([("MODE".into(), "a".into())]),
        )
        .expect("valid profile fixture");
        registry.edit(id, renamed).expect("edit profile");
        let entry = registry.get(id).expect("registered profile");
        assert_eq!(entry.profile().name(), "Renamed");
        assert_eq!(entry.review().expect("review executable").resolved, f.0.join("agent"));
        assert_ne!(
            entry.review().expect("review executable").resolved,
            shadow.0.join("agent")
        );
        fs::set_permissions(f.0.join("agent"), fs::Permissions::from_mode(0o600)).expect("set fixture permissions");
        assert!(entry.review().is_err());
    }

    #[test]
    fn symlink_change_invalidates_approval_even_after_restore() {
        let f = Fixture::new();
        let link = f.0.join("link");
        let local = f.local("link", "--acp", "a", &["app"]);
        assert!(local.review().is_err());
        symlink("bash", &link).expect("create link");
        assert!(local.review().is_err());
        fs::remove_file(&link).expect("unlink fixture");
        symlink("agent", &link).expect("create link");
        let reviewed = local.review().expect("review executable");
        assert_eq!(reviewed.resolved, f.0.join("agent"));
        assert!(reviewed.tools.contains(&ToolGroup::App));
        let id = ProfileId::generate();
        let owner = scope();
        let mut registry = Profiles::default();
        registry.insert(id, local).expect("unique profile");
        registry.approve(id, owner, reviewed).expect("approve reviewed profile");
        for target in ["other", "agent"] {
            fs::remove_file(&link).expect("unlink fixture");
            symlink(target, &link).expect("create link");
            assert!(registry.authorized(id, owner).is_none());
        }
    }
}

#[cfg(unix)]
#[test]
fn portable_acp_example_round_trips() {
    let sample = r#"{"version":1,"name":"Acme Code","protocol":"acp","command":"/opt/acme/bin/acme-code","args":["acp"],"env":["ACME_APPROVAL_MODE"],"nexusTools":{"enabled":true,"groups":["subsessions","memory"]}}"#;
    let profile = Profile::parse(sample).expect("portable ACP profile");
    assert_eq!(
        profile.0.nexus_tools.effective(),
        BTreeSet::from([ToolGroup::Subsessions, ToolGroup::Memory])
    );
    assert_eq!(profile.portable_json(), sample);
}

#[test]
fn minimal_profile_requests_nothing() {
    let profile = Profile::parse(&request().to_string()).expect("minimal profile");
    assert!(profile.environment_names().is_empty());
    assert!(profile.0.args.is_empty());
    assert!(profile.0.nexus_tools.effective().is_empty());
}

#[test]
fn tool_requests_reject_unknown_and_duplicate_fields_and_groups() {
    let mut value = request();
    for name in ["crew", "report", "bots", "browser", "unknown"] {
        value["nexusTools"] = json!({"enabled":false,"groups":[name]});
        assert!(Profile::parse(&value.to_string()).is_err());
    }
    for tools in [
        json!({"enabled":true,"groups":[],"scope":"all"}),
        json!({"enabled":true,"groups":["app","app"]}),
        json!({"enabled":true,"groups":[{"terminal":null}]}),
        json!({"enabled":true,"groups":"memory"}),
        json!({"groups":["app"]}),
        json!(null),
        json!([true, ["terminal"]]),
    ] {
        value["nexusTools"] = tools;
        assert!(Profile::parse(&value.to_string()).is_err());
    }
    for duplicate in [
        r#"{"enabled":true,"enabled":false}"#,
        r#"{"enabled":true,"groups":[],"groups":[]}"#,
    ] {
        let raw = request()
            .to_string()
            .replace('{', &format!("{{\"nexusTools\":{duplicate},"));
        assert!(Profile::parse(&raw).is_err());
    }
}
