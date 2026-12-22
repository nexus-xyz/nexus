use super::*;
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
    let legacy = root.join("legacy");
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
    assert!(!prepare_in(&mut agent, &home, &data, &legacy, false).expect("migration"));
    let config = PathBuf::from(&agent.env[CONFIG_ENV]);
    assert_eq!(fs::read_to_string(&config).expect("empty config"), "{}\n");
    let session = config.with_file_name(SESSIONS).join("one.json");
    let carried = fs::read(&session).expect("migrated session");
    assert_eq!(carried, fs::read(&old_session).expect("old session retained"));
    fs::write(&old_session, b"[]").expect("old Desktop writes");
    assert!(!prepare_in(&mut agent, &home, &data, &legacy, true).expect("sandbox launch"));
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
    assert!(prepare_in(&mut agent, &home, &data, &legacy, true).expect("sandbox launch"));
    let config = PathBuf::from(&agent.env[CONFIG_ENV]);
    assert!(prepare_in(&mut agent, &home, &data, &legacy, false).expect("launch without sandbox"));
    assert!(!config.with_file_name(SESSIONS).join("one.json").exists());

    let cli = home.join(".nexus/factory").join(SESSIONS);
    private_fs::create_dir_all(&cli).expect("CLI session directory");
    fs::write(cli.join("one.json"), b"[]").expect("CLI session");
    assert!(!prepare_in(&mut agent, &home, &data, &legacy, true).expect("resume from CLI"));
    assert_eq!(
        fs::read(config.with_file_name(SESSIONS).join("one.json")).expect("carried"),
        b"[]"
    );
}

#[test]
fn separate_data_folders_get_separate_state() {
    let (_temp, home, legacy) = fixture();
    let mut first = spawn(&home, "one");
    let mut second = first.clone();
    prepare_in(&mut first, &home, &home.join("profile-one"), &legacy, true).expect("first profile");
    prepare_in(&mut second, &home, &home.join("profile-two"), &legacy, true).expect("second profile");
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
    prepare_in(&mut agent, &home, &home.join("data"), &legacy, false).expect("migration");
    let config = Path::new(&agent.env[CONFIG_ENV]);
    assert!(!config.with_file_name(SESSIONS).join("one.json").exists());
}
