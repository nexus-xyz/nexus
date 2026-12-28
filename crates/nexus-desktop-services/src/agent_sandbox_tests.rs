use super::*;

#[cfg(unix)]
#[test]
fn desktop_service_secrets_follow_the_locked_store_and_only_migrate_the_default_cache() {
    use nexus_workbench::secret_files;

    // Each service process selects its store once. Give each case its own home and launch hook.
    const STORE: &str = "NEXUS_TEST_SECRET_STORE";
    const NAME: &str =
        "agent_sandbox::tests::desktop_service_secrets_follow_the_locked_store_and_only_migrate_the_default_cache";
    let Ok(case) = std::env::var(STORE) else {
        for case in ["default", "custom"] {
            let temp = tempfile::tempdir().expect("isolated home");
            let done = nexus_workbench::process::command(std::env::current_exe().expect("test binary"))
                .args(["--exact", NAME])
                .env(STORE, case)
                .env("HOME", temp.path())
                .status()
                .expect("run service fixture");
            assert!(done.success(), "{case} store");
            assert!(temp.path().join("checked").exists(), "service fixture ran");
        }
        return;
    };
    let home = home().expect("fixture home");
    assert!(home.starts_with(std::env::temp_dir()));
    let default = crate::paths::data_dir().expect("default store");
    let data = if case == "default" {
        default.clone()
    } else {
        home.join("custom")
    };
    let old = secret_files::write(&crate::paths::cache_dir().join(FOLDER), "session", "legacy").expect("old cache");
    let root = policy::secrets_base(&home);
    let expected = secret_files::store_base(&root, &data);
    let selected = service_secrets(&data);
    #[cfg(target_os = "linux")]
    {
        nexus_host::agent_sandbox::serve(places);
        let plan = nexus_host::agent_sandbox::plan_with_install(&home, None);
        for path in ["token", "outside-access.json", "run/service.sock"] {
            assert!(plan.files.contains(&data.join(path)));
            if data != default {
                assert!(!plan.files.contains(&default.join(path)));
            }
        }
    }
    assert_eq!(selected, expected);
    assert_eq!(owned_secrets_dir(), selected);
    assert_eq!(old.is_file(), data != default);
    let file = secret_files::write(&selected, "session", "fixture").expect("service file");
    assert_eq!(
        file.parent(),
        Some(secret_files::session_dir(&expected, "session").as_path())
    );
    std::fs::write(home.join("checked"), []).expect("fixture completed");
}

#[cfg(unix)]
#[test]
fn the_old_secrets_folder_goes_only_when_no_folder_on_its_way_is_a_link() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().expect("temp dir");
    let old_secrets = |root: &Path| root.join("nexus-desktop-gpui").join("secret-files");
    let fill = |dir: &Path| {
        std::fs::create_dir_all(dir.join("session")).expect("folders");
        std::fs::write(dir.join("session").join("value"), "words").expect("file");
    };

    let plain = temp.path().join("plain");
    fill(&old_secrets(&plain));
    remove_unless_linked(&plain, &old_secrets(&plain));
    assert!(!old_secrets(&plain).exists());
    assert!(
        plain.join("nexus-desktop-gpui").is_dir(),
        "only the secrets folder goes"
    );

    // The app's cache folder, or the cache root itself, is a link to a folder with its own `secret-files`.
    let elsewhere = temp.path().join("elsewhere");
    fill(&old_secrets(&elsewhere));
    let linked_app = temp.path().join("linked-app");
    std::fs::create_dir(&linked_app).expect("cache root");
    symlink(
        elsewhere.join("nexus-desktop-gpui"),
        linked_app.join("nexus-desktop-gpui"),
    )
    .expect("app link");
    remove_unless_linked(&linked_app, &old_secrets(&linked_app));
    let linked_root = temp.path().join("linked-root");
    symlink(&elsewhere, &linked_root).expect("root link");
    remove_unless_linked(&linked_root, &old_secrets(&linked_root));
    assert!(old_secrets(&elsewhere).join("session").join("value").is_file());
}

#[cfg(unix)]
#[test]
fn the_plan_excludes_local_service_credentials() {
    nexus_host::agent_sandbox::serve(places);
    let plan = nexus_host::agent_sandbox::plan_with_install(Path::new("/home/test-user"), None);
    let data = crate::paths::data_dir().expect("test data directory");
    assert!(plan.files.contains(&data.join("token")));
    assert!(plan.files.contains(&data.join("outside-access.json")));
    assert!(plan.closed.contains(&data.join("cloud")), "the cloud machine keys");
    let id = nexus_desktop_core::settings::APP_IDENTIFIER;
    for service in [
        nexus_desktop_core::service::socket_here(id, &data),
        data.join("run/service.sock"),
    ] {
        assert!(plan.files.contains(&service));
        let sessions = service.with_file_name("sessions.sock");
        assert!(!plan.files.contains(&sessions));
        assert!(
            !plan
                .closed
                .iter()
                .chain(&plan.runtime_dirs)
                .any(|dir| sessions.starts_with(dir))
        );
    }
}
