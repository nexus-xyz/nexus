use std::cell::RefCell;
use std::path::{Path, PathBuf};

use super::*;

/// A computer in a temporary folder, with a fake service manager that records its calls.
struct World {
    root: PathBuf,
    calls: RefCell<Vec<String>>,
    start_fails: bool,
}

impl World {
    fn new() -> World {
        let root = std::env::temp_dir().join(format!("nexus-opt-in-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("root");
        World {
            root,
            calls: RefCell::new(Vec::new()),
            start_fails: false,
        }
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn dir(&self) -> PathBuf {
        self.root.join("config/computer")
    }

    fn with<T>(&self, desktop: bool, work: impl FnOnce(&Machine) -> T) -> T {
        let (home, dir) = (self.home(), self.dir());
        let start = |manager: Manager, path: &Path| {
            self.calls
                .borrow_mut()
                .push(format!("start {manager:?} {}", path.display()));
            if self.start_fails {
                Err("launchctl bootstrap failed: denied".to_string())
            } else {
                Ok(())
            }
        };
        let stop = |manager: Manager| {
            self.calls.borrow_mut().push(format!("stop {manager:?}"));
            Ok(())
        };
        work(&Machine {
            manager: Some(Manager::Launchd),
            home: &home,
            dir: &dir,
            desktop,
            program: Some(PathBuf::from("/usr/local/bin/nexus")),
            env: vec![("NEXUS_CONFIG", "/Users/ada/.nexus/config.json".into())],
            start: &start,
            stop: &stop,
        })
    }

    fn installed(&self) -> bool {
        install::installed(Manager::Launchd, &self.home())
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_yes_on_a_cli_only_computer_starts_the_service_and_a_withdrawal_removes_it() {
    let world = World::new();
    assert_eq!(world.with(false, |m| m.yes()), Started::Installed);
    assert!(world.installed());
    let plist = Manager::Launchd.path(&world.home());
    assert_eq!(world.calls(), vec![format!("start Launchd {}", plist.display())]);
    let text = std::fs::read_to_string(&plist).expect("plist");
    assert!(text.contains("<string>/usr/local/bin/nexus</string>"), "{text}");
    assert!(
        text.contains(&world.dir().join("serve.log").display().to_string()),
        "{text}"
    );

    // A second yes leaves the running service alone.
    assert_eq!(world.with(false, |m| m.yes()), Started::Already);
    assert_eq!(world.calls().len(), 1);

    assert!(world.with(false, |m| m.withdrawn()));
    assert!(!world.installed());
    assert_eq!(world.calls().last().map(String::as_str), Some("stop Launchd"));
    assert!(!world.with(false, |m| m.withdrawn()), "nothing is left to remove");
}

#[test]
fn where_the_desktop_app_answers_a_yes_installs_nothing() {
    let world = World::new();
    assert_eq!(world.with(true, |m| m.yes()), Started::Desktop);
    assert!(!world.installed());
    assert!(world.calls().is_empty());
    assert!(!world.with(true, |m| m.withdrawn()));
}

#[test]
fn a_withdrawal_leaves_a_service_the_person_installed() {
    let world = World::new();
    // Installed by hand (`--install`) before the yes: the yes keeps it, and a withdrawal does not take it.
    install::write(
        Manager::Launchd,
        &world.home(),
        &install::Service {
            program: Path::new("/usr/local/bin/nexus"),
            env: vec![],
            log: Path::new("/tmp/serve.log"),
        },
    )
    .expect("write");
    assert_eq!(world.with(false, |m| m.yes()), Started::Already);
    assert!(!world.with(false, |m| m.withdrawn()));
    assert!(world.installed());

    // Installed by a yes, then by hand: `--install` adopts it.
    std::fs::remove_file(Manager::Launchd.path(&world.home())).expect("remove");
    assert_eq!(world.with(false, |m| m.yes()), Started::Installed);
    adopt(&world.dir());
    assert!(!world.with(false, |m| m.withdrawn()));
    assert!(world.installed());
}

#[test]
fn a_service_that_does_not_start_is_not_left_behind() {
    let mut world = World::new();
    world.start_fails = true;
    assert!(matches!(world.with(false, |m| m.yes()), Started::Failed(error) if error.contains("denied")));
    assert!(!world.installed());
    // The next withdrawal has nothing to remove: the marker went with the file.
    assert!(!world.with(false, |m| m.withdrawn()));
}
