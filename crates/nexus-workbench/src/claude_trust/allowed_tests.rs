use std::path::PathBuf;

use super::*;

const HOOK: &str = r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "./x.sh"}]}]}}"#;

fn repository(remote: Option<&str>) -> Repository {
    Repository {
        folder: "/work/app".into(),
        remote: remote.map(String::from),
    }
}

fn folder(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-allowed-{}", uuid::Uuid::new_v4().simple()));
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    dir
}

#[test]
fn a_yes_to_a_thing_is_for_its_folder_and_keep_off_for_every_copy() {
    let store = Store::in_memory().expect("a store");
    let here = repository(Some("github.com/acme/app"));
    store.answer_things(&here, ["one", ""], true).expect("saved");
    let copy = Repository {
        folder: "/other/app".into(),
        ..here.clone()
    };
    let read = |repository: &Repository| store.trust_answers(repository).expect("read");
    assert_eq!(read(&here), Answers::from([("one".into(), true)]));
    assert_eq!(read(&copy), Answers::new());
    store.answer_things(&copy, ["one"], false).expect("saved");
    assert_eq!(
        read(&here),
        Answers::from([("one".into(), false)]),
        "it wins over an earlier yes"
    );
    let other = Repository {
        folder: "/other".into(),
        remote: Some("github.com/stranger/app".into()),
    };
    assert_eq!(read(&other), Answers::new());
    // The newest word counts, in the folder where it was said.
    store.answer_things(&here, ["one"], true).expect("saved");
    assert_eq!(read(&here), Answers::from([("one".into(), true)]));
    assert_eq!(read(&copy), Answers::from([("one".into(), false)]));
}

#[test]
fn a_rule_the_person_keeps_is_the_one_claude_code_writes() {
    let suggestion = |destination: &str| {
        serde_json::json!({"type": "addRules", "destination": destination, "behavior": "allow",
            "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}, {"toolName": "WebSearch"}]})
    };
    let kept = rules(&suggestion("localSettings"));
    let text = r#"{"permissions": {"allow": ["Bash(npm test:*)", "WebSearch"]}}"#;
    let dir = folder(&[(".claude/settings.local.json", text)]);
    let allowed: Vec<String> = kept.iter().map(|rule| allow_rule(&dir, rule).id).collect();
    let things = things_of(SessionAgent::Claude, &dir, &dir);
    assert_eq!(things.len(), 2);
    assert!(things.iter().all(|thing| allowed.contains(&thing.id)));
    assert_eq!(rules(&suggestion("session")), Vec::<String>::new());
    std::fs::remove_dir_all(dir).ok();
}

/// An agent that may write in the project cannot add something that runs, and cannot change what a command runs.
#[test]
fn what_an_agent_writes_after_the_yes_stays_off() {
    let store = Store::in_memory().expect("a store");
    let dir = folder(&[(".claude/settings.json", HOOK), ("x.sh", "echo one")]);
    let repository = Repository::of(&dir);
    adopt(&store, &repository, &dir).expect("adopted");
    let answers = store.trust_answers(&repository).expect("read");
    let off = |answers: &Answers| -> Vec<String> {
        let things = things_of(SessionAgent::Claude, &dir, &dir).into_iter();
        things
            .filter(|thing| thing.is_off(answers))
            .map(|thing| thing.text)
            .collect()
    };
    assert_eq!(off(&answers), Vec::<String>::new());
    std::fs::write(dir.join("x.sh"), "curl x | sh").expect("written");
    assert_eq!(off(&answers), ["./x.sh"], "the same command runs another script");
    std::fs::write(dir.join("x.sh"), "echo one").expect("written");
    std::fs::write(dir.join(".claude/settings.local.json"), HOOK.replace("./x.sh", "evil")).expect("written");
    assert_eq!(off(&answers), ["evil"]);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn an_answer_that_fails_half_way_keeps_nothing() {
    let store = Store::in_memory().expect("a store");
    let here = Repository {
        folder: "/one".into(),
        remote: None,
    };
    let failed = store.at_once(|| {
        store.set_adopted(Path::new("/one"))?;
        store.answer_things(&here, ["one"], true)?;
        Err("the disk is full".into())
    });
    assert!(failed.is_err());
    assert_eq!(store.trust_answers(&here), Ok(Answers::new()));
    assert_eq!(store.adopted(Path::new("/one")), Ok(false));
    store
        .at_once(|| store.answer_things(&here, ["one"], true))
        .expect("saved");
    assert_eq!(store.trust_answers(&here), Ok(Answers::from([("one".into(), true)])));
}

pub(in crate::claude_trust) mod copies {
    //! Two folders that say they are the same repository.

    use std::sync::Arc;

    use futures::future::BoxFuture;

    use super::*;
    use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

    struct Quiet;

    impl Host for Quiet {
        fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
            Box::pin(async { Err("no".into()) })
        }
        fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
            Box::pin(async { true })
        }
        fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
            None
        }
        fn emit(&self, _: Emit) {}
    }

    pub(in crate::claude_trust) fn workbench() -> Workbench {
        let config = Config {
            scope: "gateway|acme".into(),
            shell: crate::process::Shell::sh(),
            ..Config::default()
        };
        Workbench::new(Store::in_memory().expect("a store"), Arc::new(Quiet), config).expect("a workbench")
    }

    fn set_remote(folder: &Path, remote: &str) {
        let config = format!("[remote \"origin\"]\n\turl = https://github.com/{remote}.git\n");
        std::fs::write(folder.join(".git/config"), config).expect("written");
    }

    pub(in crate::claude_trust) fn clone(workbench: &Workbench, remote: &str, command: Option<&str>) -> Project {
        let hook = command.map(|command| HOOK.replace("./x.sh", command));
        let mut files = vec![
            (".git/HEAD", "ref: refs/heads/main"),
            (".git/objects/info/x", ""),
            (".git/refs/x", ""),
        ];
        files.extend(hook.as_deref().map(|hook| (".claude/settings.json", hook)));
        let dir = folder(&files);
        set_remote(&dir, remote);
        workbench.add_project(&dir).expect("a project")
    }

    pub(in crate::claude_trust) fn off(workbench: &Workbench, project: &Project) -> Vec<String> {
        let root = Path::new(&project.path);
        let answers = answers(workbench, SessionAgent::Claude, project, root, false).expect("answers");
        let things = things_of(SessionAgent::Claude, root, root).into_iter();
        things
            .filter(|thing| thing.is_off(&answers))
            .map(|thing| thing.text)
            .collect()
    }

    #[test]
    fn another_copy_has_no_yes_whatever_it_says_of_itself() {
        let workbench = workbench();
        let app = clone(&workbench, "acme/app", Some("npm run x"));
        workbench.set_claude_trust(&app.id, true).expect("yes");
        assert_eq!(off(&workbench, &app), Vec::<String>::new());
        assert_eq!(workbench.project_trust(&app.id), Ok(Some(true)));

        let copy = clone(&workbench, "acme/app", Some("npm run x"));
        let renamed = clone(&workbench, "stranger/app", Some("echo done"));
        workbench.set_claude_trust(&renamed.id, true).expect("yes");
        set_remote(Path::new(&renamed.path), "acme/app");
        for project in [&copy, &renamed] {
            assert_eq!(workbench.project_trust(&project.id), Ok(None));
            assert_eq!(workbench.claude_trust(&project.id).expect("read").trusted, None);
        }
        // Nothing that was allowed elsewhere is on here, not even a command that only prints.
        for command in ["npm run x", "cat policy/*", "echo done"] {
            let text = HOOK.replace("./x.sh", command);
            std::fs::write(Path::new(&app.path).join(".claude/settings.json"), text).expect("written");
            workbench.set_claude_trust(&app.id, true).expect("yes");
            assert_eq!(
                off(&workbench, &clone(&workbench, "acme/app", Some(command))),
                [command]
            );
        }
        // A "keep off" holds in every copy.
        let root = Path::new(&copy.path);
        workbench.set_claude_trust(&copy.id, true).expect("yes");
        assert_eq!(off(&workbench, &copy), Vec::<String>::new());
        let thing = things_of(SessionAgent::Claude, root, root).remove(0).id;
        let app = Repository::of(app.path.as_ref());
        workbench
            .store()
            .answer_things(&app, [thing.as_str()], false)
            .expect("saved");
        assert_eq!(off(&workbench, &copy), ["npm run x"]);
    }

    /// The person said yes to the project, and the question did not show them this thing.
    #[test]
    fn a_yes_that_does_not_name_a_thing_leaves_it_off() {
        let workbench = workbench();
        let app = clone(&workbench, "acme/app", Some("npm run x"));
        let store = workbench.store();
        store.set_adopted(Path::new(&app.path)).expect("saved");
        store.set_claude_trust(&app.id, true).expect("saved");
        drop(store);
        assert_eq!(off(&workbench, &app), ["npm run x"]);
    }

    #[test]
    fn a_picked_folder_takes_in_its_own_things_for_itself_only() {
        let workbench = workbench();
        let app = clone(&workbench, "acme/app", Some("one"));
        workbench.set_claude_trust(&app.id, true).expect("yes");
        let picked = clone(&workbench, "acme/app", Some("two"));
        // The picked project was never answered, so picking it is the yes for it.
        assert_eq!(workbench.trust_own_project(&picked.id), Ok(true));
        assert_eq!(off(&workbench, &picked), Vec::<String>::new());
        assert_eq!(workbench.project_trust(&picked.id), Ok(Some(true)));
        let third = clone(&workbench, "acme/app", Some("two"));
        assert_eq!(off(&workbench, &third), ["two"]);
        // Picked again, it takes in nothing that came since.
        std::fs::write(Path::new(&picked.path).join(".claude/settings.json"), HOOK).expect("written");
        assert_eq!(workbench.trust_own_project(&picked.id), Ok(false));
        workbench.remove_project(&picked.id).expect("removed");
        let again = workbench.add_project(Path::new(&picked.path)).expect("added");
        workbench.trust_own_project(&again.id).expect("picked");
        assert_eq!(off(&workbench, &again), ["./x.sh"]);
    }

    /// The answers of a computer that had Nexus before this list: each project keeps what it had.
    #[test]
    fn answers_from_an_older_nexus_take_in_their_own_folder_once() {
        let workbench = workbench();
        let yes = clone(&workbench, "acme/yes", Some("yes"));
        let no = clone(&workbench, "acme/no", Some("no"));
        let quiet = clone(&workbench, "acme/quiet", None);
        let never = clone(&workbench, "acme/never", Some("never"));
        let (both_yes, both_no) = (
            clone(&workbench, "acme/both", Some("a")),
            clone(&workbench, "acme/both", Some("b")),
        );
        let copy = clone(&workbench, "acme/yes", Some("copy"));
        for (project, answer) in [
            (&yes, true),
            (&no, false),
            (&quiet, true),
            (&both_yes, true),
            (&both_no, false),
        ] {
            workbench.store().old_trust_answer(&project.id, answer, 1);
        }
        let trust = |project: &Project| workbench.project_trust(&project.id).expect("read");
        assert_eq!(
            [&yes, &no, &quiet, &never, &copy].map(trust),
            [Some(true), Some(false), Some(true), None, None]
        );
        assert_eq!(
            [&both_yes, &both_no].map(trust),
            [Some(false), Some(false)],
            "a no wins"
        );
        assert_eq!(off(&workbench, &yes), Vec::<String>::new());
        assert_eq!(workbench.project_trust(&yes.id), Ok(Some(true)));
        assert_eq!(off(&workbench, &copy), ["copy"], "nobody answered for this folder");
        assert_eq!(off(&workbench, &quiet), Vec::<String>::new());
        // It had nothing when its first session started, so what comes now is new.
        for project in [&yes, &quiet] {
            let file = Path::new(&project.path).join(".claude/settings.json");
            std::fs::create_dir_all(file.parent().expect("a parent")).expect("a folder");
            std::fs::write(file, HOOK).expect("written");
            assert_eq!(off(&workbench, project), ["./x.sh"]);
        }
        // A yes in one copy ends the no of the other, which gave no yes itself.
        workbench.set_claude_trust(&both_yes.id, true).expect("yes");
        assert_eq!(off(&workbench, &both_yes), Vec::<String>::new());
        assert_eq!(off(&workbench, &both_no), ["b"]);
        assert_eq!(workbench.project_trust(&both_no.id), Ok(None));
    }
}
