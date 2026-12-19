#[test]
fn the_registry_stays_closed_on_every_sandbox_plan() {
    use nexus_desktop_core::agent_sandbox::{Os, plan};

    let home = crate::paths::test_root().join("home");
    let registry = crate::paths::local_acp_dir().expect("registry path");
    for os in [Os::Linux, Os::Mac, Os::Windows] {
        let plan = plan(os, &home, &|_| None, None, false, None);
        assert!(plan.closed.iter().any(|dir| registry.starts_with(dir)), "{os:?}");
        assert!(
            plan.open
                .iter()
                .all(|dir| !registry.starts_with(dir) && !dir.starts_with(&registry)),
            "{os:?}"
        );
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::super::*;
    #[test]
    fn installation_checks_directory_privacy_before_reading_the_saved_id() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let root = tempfile::tempdir().expect("local ACP parent");
        let dir = root.path().join("local-acp");
        let id = installation_in(&dir).expect("create the installation in a private directory");
        assert_eq!(
            std::fs::metadata(&dir)
                .expect("read directory mode")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            installation_in(&dir).expect("read the existing ID in the private directory"),
            id
        );

        let link = root.path().join("link");
        symlink(&dir, &link).expect("link to the private directory");
        assert!(installation_in(&link).is_err());

        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
            .expect("make the existing directory permissive");
        let error = installation_in(&dir).expect_err("refuse the existing ID in a permissive directory");
        assert!(error.contains("no group or other access"), "{error}");
        assert_eq!(
            std::fs::metadata(&dir)
                .expect("read directory mode")
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("installation")).expect("read the untouched file"),
            id.to_string()
        );
    }

    #[test]
    fn installation_refuses_links_and_non_regular_identity_files() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().expect("private parent");
        let dir = root.path().join("local-acp");
        nexus_client::config::create_private_dir(&dir).expect("private directory");
        let path = dir.join("installation");
        let target = root.path().join("external");
        symlink(&target, &path).expect("dangling link");
        assert!(installation_in(&dir).is_err());
        assert!(!target.exists());
        std::fs::write(&target, Uuid::new_v4().to_string()).expect("external ID");
        assert!(installation_in(&dir).is_err());
        std::fs::remove_file(&path).expect("remove fixture link");
        std::fs::create_dir(&path).expect("non-regular ID");
        assert!(installation_in(&dir).is_err());
    }

    #[test]
    fn concurrent_installations_share_the_persisted_identity() {
        let root = tempfile::tempdir().expect("private parent");
        let dir = root.path().join("local-acp");
        nexus_client::config::create_private_dir(&dir).expect("private directory");
        let barrier = std::sync::Barrier::new(2);
        let open = || {
            barrier.wait();
            installation_in(&dir).expect("open installation")
        };
        let (first, second) = std::thread::scope(|scope| {
            let other = scope.spawn(open);
            (open(), other.join().expect("join installer"))
        });
        assert_eq!(first, second);
        assert_eq!(installation_in(&dir).expect("reopen"), first);
    }

    fn fixture_registry(home: &Path) -> PathBuf {
        let test_home = crate::paths::test_root().join("home");
        let registry = crate::paths::local_acp_dir().expect("registry path");
        home.join(registry.strip_prefix(test_home).expect("registry under home"))
    }

    #[test]
    fn registry_creation_makes_private_directories() {
        use std::os::unix::fs::PermissionsExt;

        let home = tempfile::tempdir().expect("home");
        let dir = fixture_registry(home.path());
        assert!(profile_database_path(&dir, false).is_err());
        assert!(!dir.parent().unwrap().exists());

        let path = profile_database_path(&dir, true).expect("create registry");
        assert_eq!(profile_database_path(&dir, false).expect("read registry"), path);
        for folder in [&dir, dir.parent().unwrap()] {
            assert_eq!(std::fs::metadata(folder).unwrap().permissions().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn registry_open_refuses_symlinked_directories() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let home = tempfile::tempdir().expect("home");
        let outside = tempfile::tempdir().expect("outside home");
        std::fs::set_permissions(outside.path(), std::fs::Permissions::from_mode(0o700))
            .expect("make the link target a valid private directory");
        let dir = fixture_registry(home.path());
        let nexus = dir.parent().unwrap();
        symlink(outside.path(), nexus).expect("link .nexus");
        assert!(profile_database_path(&dir, true).is_err());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);

        std::fs::remove_file(nexus).expect("remove fixture link");
        std::fs::create_dir(nexus).expect("create .nexus");
        std::fs::set_permissions(nexus, std::fs::Permissions::from_mode(0o755)).expect("allow traversing .nexus");
        symlink(outside.path(), &dir).expect("link local-acp");
        assert!(profile_database_path(&dir, true).is_err());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);

        std::fs::remove_file(&dir).expect("remove fixture link");
        profile_database_path(&dir, true).expect("create the registry under an existing .nexus");
    }

    #[test]
    fn registry_open_refuses_symlinked_sqlite_files() {
        use std::os::unix::fs::symlink;

        let home = tempfile::tempdir().expect("home");
        let dir = fixture_registry(home.path());
        check_registry_dir(&dir, true).expect("private registry directory");
        let path = dir.join("profiles.sqlite3");
        let outside = home.path().join("outside");
        symlink(&outside, &path).expect("redirect registry");
        assert!(profile_database_path(&dir, true).is_err());
        assert!(!outside.exists());

        std::fs::remove_file(path).expect("remove fixture link");
        profile_database_path(&dir, true).expect("create registry");
        symlink(&outside, dir.join("profiles.sqlite3-journal")).expect("redirect rollback journal");
        assert!(profile_database_path(&dir, false).is_err());
    }

    #[test]
    fn data_stores_keep_separate_identities_in_one_registry() {
        use std::os::unix::fs::symlink;

        let home = crate::paths::test_root().join("home");
        std::fs::create_dir_all(&home).expect("test home");
        let stores = tempfile::tempdir().expect("data store parent");
        let first = stores.path().join("first");
        let second = stores.path().join("second");
        let alias = stores.path().join("first-alias");
        std::fs::create_dir(&first).expect("first data store");
        std::fs::create_dir(&second).expect("second data store");
        symlink(&first, &alias).expect("alias for the first data store");

        let first_id = installation(&first).expect("first identity");
        let db = profile_database().expect("create the shared database");
        let second_id = installation(&second).expect("second identity");
        assert_ne!(first_id, second_id);
        assert_eq!(current_installation(&alias).expect("aliased identity"), first_id);
        assert_eq!(current_installation(&second).expect("second identity"), second_id);
        assert_eq!(existing_profile_database().expect("shared database"), db);

        for data in [first, second] {
            let installation = installation_dir(&data, false).expect("installation path");
            assert_eq!(installation.parent(), db.parent());
            assert!(!data.join("local-acp").exists());
        }
    }
}
