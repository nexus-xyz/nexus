use super::*;

const GATEWAY: &str = "https://gateway.test";

struct Engine {
    data: tempfile::TempDir,
    vault: Vault,
}

impl Engine {
    fn with(vault: Vault) -> Engine {
        Engine {
            data: tempfile::tempdir().expect("a folder"),
            vault,
        }
    }

    fn settings(&self) -> PathBuf {
        self.data.path().join("settings.json")
    }

    fn file(&self) -> PathBuf {
        file(self.data.path(), &self.settings())
    }

    /// The engine as it starts.
    fn starts(&self) -> KeptSignIn {
        self.starts_for(GATEWAY)
    }

    fn starts_for(&self, gateway: &str) -> KeptSignIn {
        KeptSignIn::new(self.vault.clone(), self.data.path(), &self.settings(), gateway.into())
    }

    /// The Gateway and the token that its next start signs in with.
    fn next(&self) -> Option<(String, String)> {
        let saved = self.starts().saved()?;
        Some((saved.gateway, saved.token.to_string()))
    }

    fn signs_in(&self, keep: Option<(&str, &str)>) -> Option<String> {
        self.starts().change(keep, || Ok(())).expect("signed in")
    }
}

fn memory() -> Engine {
    Engine::with(Vault::Memory(Default::default()))
}

fn is(gateway: &str, token: &str) -> Option<(String, String)> {
    Some((gateway.into(), token.into()))
}

#[test]
fn the_last_sign_in_alone_comes_back_and_only_when_the_app_asked() {
    let engine = memory();
    assert_eq!(engine.next(), None);
    assert_eq!(engine.signs_in(Some((GATEWAY, "nxc_first"))), None);
    assert!(engine.starts().is_kept());
    assert_eq!(engine.next(), is(GATEWAY, "nxc_first"));
    assert_eq!(engine.signs_in(Some((GATEWAY, "nxc_second"))), None);
    assert_eq!(engine.next(), is(GATEWAY, "nxc_second"));
    let other = "https://other.test";
    let started = engine.starts_for(other);
    assert!(
        started.saved().is_none() && !started.is_kept(),
        "it is another Gateway's"
    );
    assert_eq!(started.change(Some((other, "nxc_third")), || Ok(())), Ok(None));
    assert_eq!(started.saved().expect("the third").token.as_str(), "nxc_third");
    assert_eq!(engine.next(), None);
    let file = std::fs::read_to_string(engine.file()).expect("the file");
    assert!(!file.contains("nxc_"), "{file}");

    // An app that does not ask: the earlier account does not come back either.
    assert_eq!(engine.signs_in(None), None);
    assert_eq!(engine.next(), None);
    let Vault::Memory(entries) = &engine.vault else {
        unreachable!("made in memory");
    };
    assert!(entries.lock().expect("lock").is_empty(), "nothing stays in the store");
}

#[test]
fn two_engines_on_a_computer_keep_their_own() {
    let one = memory();
    let two = Engine::with(one.vault.clone());
    one.signs_in(Some((GATEWAY, "nxc_one")));
    two.signs_in(Some((GATEWAY, "nxc_two")));
    assert_eq!(one.next(), is(GATEWAY, "nxc_one"));
    two.signs_in(None);
    assert_eq!((one.next(), two.next()), (is(GATEWAY, "nxc_one"), None));
    // The file of the first one, in the folder of the second.
    std::fs::copy(one.file(), two.file()).expect("copy");
    assert_eq!(two.next(), None);
}

#[cfg(unix)]
#[test]
fn the_first_start_finds_the_same_entry_as_the_next_when_the_path_has_a_link() {
    let root = tempfile::tempdir().expect("a folder");
    let (real, link) = (root.path().join("real"), root.path().join("link"));
    std::fs::create_dir(&real).expect("the real folder");
    std::os::unix::fs::symlink(&real, &link).expect("the link");
    let vault = Vault::Memory(Default::default());
    let settings = root.path().join("settings.json");
    let starts = || KeptSignIn::new(vault.clone(), &link.join("data"), &settings, GATEWAY.into());
    let first = starts();
    assert_eq!(first.change(Some((GATEWAY, "nxc_first")), || Ok(())), Ok(None));
    assert!(starts().saved().is_some());
}

/// A damaged file stands for a store that does not answer.
#[test]
fn a_store_that_does_not_answer_is_said_and_brings_nothing_back() {
    let folder = tempfile::tempdir().expect("a folder");
    let store = folder.path().join("vault.json");
    let engine = Engine::with(Vault::File(store.clone()));
    engine.signs_in(Some((GATEWAY, "nxc_first")));
    let good = std::fs::read(&store).expect("the store");
    std::fs::write(&store, "damaged").expect("write");

    let mut applied = false;
    let said = engine.starts().change(Some((GATEWAY, "nxc_second")), || {
        applied = true;
        Ok(())
    });
    let said = said.expect("signed in").expect("what the store did not do");
    assert!(
        applied && said.contains("could not save") && !said.contains("nxc_"),
        "{said}"
    );
    let said = engine.signs_in(None).expect("the entry stays");
    assert!(said.contains("could not delete"), "{said}");

    // The store answers again, with the first account in it.
    std::fs::write(&store, good).expect("write");
    assert_eq!(engine.next(), None);
    let left = std::fs::read_to_string(&store).expect("the store");
    assert!(!left.contains("nxc_"), "deleted at the start: {left}");
}

#[test]
fn a_sign_in_stops_when_the_earlier_one_would_come_back() {
    let engine = memory();
    // Nothing can read or replace it.
    std::fs::create_dir(engine.file()).expect("a folder in its place");
    let stopped = engine.starts().change(None, || panic!("the account changed"));
    assert!(matches!(stopped, Err(NotDone::StillKept(_))), "{stopped:?}");
}

/// The folder takes no change, so the small file still names the entry.
#[cfg(unix)]
#[test]
fn a_sign_out_holds_when_the_file_or_the_store_takes_it_and_says_when_neither_does() {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = tempfile::tempdir().expect("a folder");
    let store = folder.path().join("vault.json");
    let engine = Engine::with(Vault::File(store.clone()));
    let locked = |on: bool| {
        let mode = std::fs::Permissions::from_mode(if on { 0o500 } else { 0o700 });
        std::fs::set_permissions(engine.data.path(), mode).expect("the folder's rights");
    };
    engine.signs_in(Some((GATEWAY, "nxc_first")));
    locked(true);
    assert_eq!(engine.starts().end(|| Ok(())), Ok(None));
    assert_eq!(engine.next(), None);
    locked(false);

    engine.signs_in(Some((GATEWAY, "nxc_second")));
    locked(true);
    std::fs::write(&store, "damaged").expect("write");
    let mut ended = false;
    let said = engine.starts().end(|| {
        ended = true;
        Ok(())
    });
    locked(false);
    assert!(ended, "the account of this run ends at once");
    assert!(matches!(said, Err(NotDone::StillKept(_))), "{said:?}");
}

#[test]
fn a_sign_in_that_gateway_ended_goes_and_a_newer_one_stays() {
    let engine = memory();
    engine.signs_in(Some((GATEWAY, "nxc_first")));
    let first = engine.starts().saved().expect("the first");
    engine.signs_in(Some((GATEWAY, "nxc_second")));
    engine.starts().ended(&first);
    assert_eq!(engine.next(), is(GATEWAY, "nxc_second"));
    let second = engine.starts().saved().expect("the second");
    engine.starts().ended(&second);
    assert_eq!(engine.next(), None);
}

#[test]
fn a_pinned_organization_is_the_only_one_it_signs_in_to() {
    let signs_in = |policy: fn() -> Policy, id: &str, slug: &str| {
        let engine = memory();
        engine.signs_in(Some((GATEWAY, "nxc_saved")));
        let mut source = engine.starts();
        source.policy = policy;
        let org = Org {
            id: id.into(),
            slug: Some(slug.into()),
        };
        source.sign_in(&source.saved().expect("a sign-in"), &org).is_some()
    };
    let pinned = || Policy {
        organization: Some("acme".into()),
        allow_organization_switching: false,
        ..Policy::default()
    };
    assert!(signs_in(pinned, "t_1", "acme"));
    assert!(!signs_in(pinned, "t_2", "personal"));
    assert!(signs_in(Policy::default, "t_2", "personal"));
}

/// The real Keychain or Credential Manager, on a CI machine only: never the store of a developer. The entry's name has
/// the throwaway folder in it.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn the_systems_own_store_keeps_it_and_forgets_it_with_no_dialog() {
    if std::env::var_os("CI").is_none() {
        eprintln!("Skipped: it changes the real store. It runs on a CI machine only.");
        return;
    }
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let engine = Engine::with(Vault::Os);
        let kept = engine.signs_in(Some((GATEWAY, "nxc_first")));
        let first = engine.next();
        let replaced = engine.signs_in(Some((GATEWAY, "nxc_second")));
        let second = engine.next();
        let forgotten = engine.signs_in(None);
        let account = engine.starts().account(GATEWAY);
        let _ = answer.send((kept, first, replaced, second, forgotten, engine.vault.try_get(&account)));
    });
    let answered = answered.recv_timeout(std::time::Duration::from_secs(60));
    let (kept, first, replaced, second, forgotten, left) = answered.expect("a dialog waits for the person");
    assert_eq!((kept, replaced, forgotten), (None, None, None));
    assert_eq!(first, is(GATEWAY, "nxc_first"));
    assert_eq!(second, is(GATEWAY, "nxc_second"));
    assert_eq!(left, Ok(None));
}

/// The Mac's real keychain, with a throwaway entry, on a CI machine only: never in the keychain of a developer.
#[cfg(target_os = "macos")]
#[test]
fn an_entry_that_another_program_made_is_refused_with_no_dialog() {
    use nexus_desktop_core::own_keychain::{OsStore, Store as _};

    if std::env::var_os("CI").is_none() {
        eprintln!("Keychain test skipped. It runs on a CI machine only.");
        return;
    }
    let service = format!("xyz.nexus.test-saved-sign-in-{}", std::process::id());
    let security = |args: &[&str]| {
        let mut command = nexus_workbench::process::command("/usr/bin/security");
        command.args(args).args(["-s", &service]);
        command.output().expect("run security").status.success()
    };
    // macOS lets only `security` read this one without a question.
    let made = security(&["add-generic-password", "-a", "other", "-w", "nxc_other"]);
    let read = {
        let (answer, answered) = std::sync::mpsc::channel();
        let service = service.clone();
        std::thread::spawn(move || answer.send(OsStore.read_unasked(&service, "other")));
        answered.recv_timeout(std::time::Duration::from_secs(10))
    };
    let own = OsStore
        .write(&service, "own", "nxc_own")
        .and_then(|()| OsStore.read_unasked(&service, "own"));
    security(&["delete-generic-password", "-a", "other"]);
    let _ = OsStore.delete(&service, "own");

    assert!(made, "the other program's entry");
    assert!(read.expect("a dialog waits for the person").is_err());
    assert_eq!(own, Ok(Some("nxc_own".into())));
}
