use super::*;
use crate::agent_cli_config::CONFIG_ENV;
use crate::process::Spawn;

fn spawn(root: &Path, id: &str) -> Spawn {
    Spawn {
        program: "nexus".into(),
        args: vec!["__agent".into(), "--session".into(), id.into()],
        env: Default::default(),
        cwd: root.into(),
    }
}

fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().expect("fixture");
    let root = temp.path().canonicalize().expect("fixture path");
    let home = root.join("home");
    private_fs::create_dir(&home).expect("home folder");
    let legacy = home.join("data").join(DIR);
    fs::create_dir_all(legacy.join(SESSIONS)).expect("legacy folder");
    (temp, home, legacy)
}

#[test]
fn migration_preserves_the_session_but_ignores_the_previous_config_and_late_writes() {
    let (_temp, home, legacy) = fixture();
    let old_session = legacy.join(SESSIONS).join("one.json");
    fs::write(&old_session, br#"[{"role":"user","content":"Earlier turn"}]"#).expect("old session");
    fs::write(legacy.join(FILE), br#"{"gateway":"https://old.invalid"}"#).expect("old config");
    let data = home.join("data");
    let mut agent = spawn(&home, "one");
    assert!(
        prepare_in(&mut agent, &home, &data, false)
            .expect("migration")
            .is_none()
    );
    let config = PathBuf::from(&agent.env[CONFIG_ENV]);
    assert_eq!(fs::read_to_string(&config).expect("empty config"), "{}\n");
    let session = config.with_file_name(SESSIONS).join("one.json");
    let carried = fs::read(&session).expect("migrated session");
    assert_eq!(carried, fs::read(&old_session).expect("old session retained"));
    fs::write(&old_session, b"[]").expect("old Desktop writes");
    assert!(
        prepare_in(&mut agent, &home, &data, true)
            .expect("sandbox launch")
            .is_none()
    );
    assert_eq!(agent.env[CONFIG_ENV], config.to_str().expect("config path"));
    assert_eq!(fs::read(&session).expect("protected session"), carried);
}

#[test]
fn a_sandboxed_first_launch_never_imports_legacy_or_custom_cli_context() {
    let (_temp, home, legacy) = fixture();
    fs::write(legacy.join(SESSIONS).join("one.json"), b"[]").expect("old session");
    let data = home.join("data");
    let mut agent = spawn(&home, "one");
    agent
        .env
        .insert(CONFIG_ENV.into(), legacy.join(FILE).display().to_string());
    assert!(
        prepare_in(&mut agent, &home, &data, true)
            .expect("sandbox launch")
            .is_some()
    );
    let config = PathBuf::from(&agent.env[CONFIG_ENV]);
    agent
        .env
        .insert(CONFIG_ENV.into(), legacy.join(FILE).display().to_string());
    assert!(
        prepare_in(&mut agent, &home, &data, false)
            .expect("launch without sandbox")
            .is_some()
    );
    assert!(!config.with_file_name(SESSIONS).join("one.json").exists());

    let cli = home.join(".nexus/factory").join(SESSIONS);
    private_fs::create_dir_all(&cli).expect("CLI session directory");
    fs::write(cli.join("one.json"), b"[]").expect("CLI session");
    assert!(
        prepare_in(&mut agent, &home, &data, true)
            .expect("carry stale CLI copy")
            .is_some()
    );
    let notice = prepare_in(&mut agent, &home, &data, true)
        .expect("retry after stopping before startup")
        .expect("notice remains pending");
    notice.started().expect("agent started");
    assert!(
        prepare_in(&mut agent, &home, &data, true)
            .expect("resume after startup")
            .is_none()
    );
    assert_eq!(
        fs::read(config.with_file_name(SESSIONS).join("one.json")).expect("carried"),
        b"[]"
    );
}

#[test]
fn separate_data_folders_get_separate_state() {
    let (_temp, home, _legacy) = fixture();
    let mut first = spawn(&home, "one");
    let mut second = first.clone();
    prepare_in(&mut first, &home, &home.join("profile-one"), true).expect("first profile");
    prepare_in(&mut second, &home, &home.join("profile-two"), true).expect("second profile");
    assert_ne!(first.env[CONFIG_ENV], second.env[CONFIG_ENV]);
    for config in [&first.env[CONFIG_ENV], &second.env[CONFIG_ENV]] {
        assert!(Path::new(config).starts_with(home.join(".nexus").join(ROOT)));
    }
}

#[cfg(unix)]
#[test]
fn legacy_session_links_are_ignored() {
    let (_temp, home, legacy) = fixture();
    let elsewhere = home.join("outside.json");
    fs::write(&elsewhere, b"[]").expect("other file");
    std::os::unix::fs::symlink(elsewhere, legacy.join(SESSIONS).join("one.json")).expect("legacy link");
    let mut agent = spawn(&home, "one");
    prepare_in(&mut agent, &home, &home.join("data"), false).expect("migration");
    let config = Path::new(&agent.env[CONFIG_ENV]);
    assert!(!config.with_file_name(SESSIONS).join("one.json").exists());
}

#[cfg(unix)]
#[test]
fn a_sandbox_home_requires_ancestors_the_user_cannot_change() {
    use nix::errno::Errno::{EACCES, EROFS};
    assert!(stable_ancestor(0, 1000, Err(EACCES)));
    assert!(stable_ancestor(0, 1000, Err(EROFS)));
    assert!(!stable_ancestor(0, 1000, Ok(())));
    assert!(!stable_ancestor(1000, 1000, Err(EROFS)));

    let (_temp, home, _) = fixture();
    let mut agent = spawn(&home, "one");
    let error = prepare(&mut agent, &home, &home.join("data"), true).expect_err("writable ancestor");
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(!home.join(".nexus").exists());
}

#[cfg(unix)]
#[test]
fn preserves_group_writable_cli_history_with_private_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let (_temp, home, _) = fixture();
    let data = home.join("data");
    let nexus = home.join(".nexus");
    let custom = home.join("custom");
    let source = custom.join(SESSIONS).join("one.json");
    fs::create_dir_all(source.parent().expect("CLI sessions folder")).expect("sessions");
    fs::create_dir(&nexus).expect("Nexus folder");
    for folder in [&home, &nexus] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o775)).expect("shared parent mode");
    }
    fs::write(&source, b"[]").expect("CLI session");
    fs::set_permissions(&source, fs::Permissions::from_mode(0o664)).expect("old CLI mode");
    let mut agent = spawn(&home, "one");
    agent.env.insert(CONFIG_ENV.into(), "custom/config.json".into());
    prepare(&mut agent, &home, &data, false).expect("carry custom CLI context without sandbox");
    let target = Path::new(&agent.env[CONFIG_ENV])
        .with_file_name(SESSIONS)
        .join("one.json");
    assert_eq!(fs::read(&target).expect("carried context"), b"[]");
    let mode = |path: &Path| fs::metadata(path).expect("mode").permissions().mode() & 0o777;
    assert_eq!(mode(&source), 0o664);
    assert_eq!(mode(&target), 0o600);

    fs::set_permissions(&target, fs::Permissions::from_mode(0o664)).expect("old protected file mode");
    prepare(&mut agent, &home, &data, false).expect("harden existing context");
    assert_eq!(mode(&target), 0o600);
}

#[test]
fn an_interrupted_copy_does_not_override_the_first_published_policy() {
    const FIXTURE: &str = "NEXUS_STATE_MIGRATION_FIXTURE";
    const TEST: &str =
        "agent_cli_config::desktop::tests::an_interrupted_copy_does_not_override_the_first_published_policy";
    if let Some(mode) = std::env::var_os(FIXTURE) {
        let home = PathBuf::from(std::env::var_os("NEXUS_STATE_TEST_HOME").expect("fixture home"));
        let data = home.join("data");
        let mut agent = spawn(&home, "one");
        prepare_in(&mut agent, &home, &data, mode == "sandbox").expect("first start");
        return;
    }

    let (_temp, home, legacy) = fixture();
    let root = home.join(".nexus").join(ROOT);
    let profile = profile_dir(&root, &home.join("data")).expect("profile");
    let staged = profile.with_extension("staged");
    for dir in [home.join(".nexus"), root, staged.clone(), staged.join(SESSIONS)] {
        private_fs::create_dir(&dir).expect("interrupted copy");
    }
    private_fs::write(&staged.join(SESSIONS).join("one.json"), b"partial").expect("interrupted data");
    fs::write(legacy.join(SESSIONS).join("one.json"), b"[]").expect("legacy data");
    for mode in ["sandbox", "unconfined"] {
        let status = crate::process::command(std::env::current_exe().expect("test executable"))
            .args(["--exact", TEST])
            .env(FIXTURE, mode)
            .env("NEXUS_STATE_TEST_HOME", &home)
            .status()
            .expect("launch migration process");
        assert!(status.success(), "{mode}");
        assert_eq!(
            fs::read_to_string(profile.join(POLICY)).expect("published decision"),
            "skipped"
        );
        assert!(!profile.join(SESSIONS).join("one.json").exists());
        assert!(!staged.exists());
    }
}
