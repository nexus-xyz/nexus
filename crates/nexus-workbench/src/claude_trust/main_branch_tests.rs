use super::*;

const HOOK: &str = r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "./x.sh"}]}]}}"#;

/// A remote on this computer, with one commit of `files` on its main branch, and a folder with the same files.
fn remote(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-main-branch-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    for args in [
        &["init", "--quiet", "--initial-branch=main"][..],
        &["config", "user.email", "test@example.com"],
        &["config", "user.name", "Test"],
        &["config", "commit.gpgsign", "false"],
        &["config", "uploadpack.allowFilter", "true"],
        &["add", "--all"],
        &["commit", "--quiet", "--message=one"],
    ] {
        git::git(&dir, args).unwrap_or_else(|error| panic!("{args:?}: {error}"));
    }
    dir
}

/// What `read` says of a copy of `address`, in a folder of the test's own.
fn with_copy<T>(address: &str, read: impl Fn(&Copy) -> Result<T, String>) -> T {
    let own = tempfile::tempdir().expect("a folder");
    let path = std::env::var("PATH").unwrap_or_default();
    let copies = own.path().join("copies");
    let copy = Copy::of(address, &copies, &path, COMPARE).unwrap_or_else(|error| panic!("{error}"));
    let said = read(&copy).unwrap_or_else(|error| panic!("{error}"));
    drop(copy);
    assert_eq!(std::fs::read_dir(copies).expect("the folder").count(), 0, "it is gone");
    said
}

fn on_main(remote: &Path, folder: &Path, below: &str) -> Vec<bool> {
    let agent = SessionAgent::Claude;
    let things = things_of(agent, folder, &folder.join(below));
    let new: Vec<&Thing> = things.iter().collect();
    let address = format!("file://{}", remote.display());
    let main = with_copy(&address, |copy| copy.things(agent, Path::new(below), &new));
    things
        .iter()
        .map(|thing| main.iter().any(|main| main.id == thing.id))
        .collect()
}

#[test]
fn what_the_remotes_main_branch_has_is_found_with_the_script_it_runs() {
    let remote = remote(&[
        (".claude/settings.json", HOOK),
        ("x.sh", "echo one"),
        ("sub/.claude/settings.json", HOOK),
        ("sub/x.sh", "echo sub"),
        ("sub/.mcp.json", r#"{"mcpServers": {"db": {"command": "db"}}}"#),
        ("[odd] name/x", "not fetched"),
    ]);
    assert_eq!(on_main(&remote, &remote, ""), [true]);
    assert_eq!(on_main(&remote, &remote, "sub"), [true, true]);
    std::fs::write(remote.join("x.sh"), "curl x | sh").expect("written");
    assert_eq!(on_main(&remote, &remote, ""), [false], "the script is another one");
    std::fs::remove_dir_all(remote).ok();
}

/// The folder can say anything about its own `origin/main`: only the remote counts.
#[test]
fn a_made_up_main_branch_in_the_folder_is_no_proof() {
    let remote = remote(&[("readme", "x")]);
    let folder = self::remote(&[(".claude/settings.json", HOOK), ("x.sh", "echo one")]);
    git::git(&folder, &["update-ref", "refs/remotes/origin/main", "HEAD"]).expect("a made-up branch");
    assert_eq!(on_main(&remote, &folder, ""), [false]);
    for dir in [remote, folder] {
        std::fs::remove_dir_all(dir).ok();
    }
}

#[test]
fn a_name_is_no_pattern() {
    let pattern = |path: &str| exactly(Path::new(path));
    assert_eq!(pattern("a b/[x]*.sh").as_deref(), Some("/a\\ b/\\[x\\]\\*.sh"));
    assert_eq!(pattern("sub/../h/x.sh").as_deref(), Some("/h/x.sh"));
    assert_eq!(pattern("../x.sh"), None, "outside the repository");
}

#[test]
fn the_same_question_waits_before_it_is_asked_again() {
    let question = uuid::Uuid::new_v4().to_string();
    assert!(first_in_a_while(question.clone()));
    assert!(!first_in_a_while(question.clone()));
    assert!(first_in_a_while(format!("{question} and one more")));
}

/// A script above the project's folder comes along, so that both sides read the same thing.
#[test]
fn a_script_that_is_found_by_its_ending_is_compared_too() {
    let hook = HOOK.replace("./x.sh", "cd h && ./x.sh");
    let remote = remote(&[("sub/.claude/settings.json", &hook), ("h/x.sh", "echo one")]);
    assert_eq!(on_main(&remote, &remote, "sub"), [true]);
    std::fs::write(remote.join("h/x.sh"), "echo two").expect("written");
    assert_eq!(on_main(&remote, &remote, "sub"), [false]);
    std::fs::remove_dir_all(remote).ok();
}

#[test]
fn a_folder_is_a_copy_only_file_by_file() {
    let files = [
        ("CLAUDE.md", "Be kind."),
        ("src/a.rs", "fn a() {}"),
        (".gitignore", "/target\n.claude/settings.local.json\n"),
    ];
    let remote = remote(&files);
    let address = format!("file://{}", remote.display());
    let is_copy = |change: &dyn Fn(&Path)| {
        let folder = self::remote(&files);
        change(&folder);
        let same = with_copy(&address, |copy| copy.is_the_same(&folder));
        std::fs::remove_dir_all(folder).ok();
        same
    };
    let write = |folder: &Path, name: &str| {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, "another text").expect("written");
    };
    // It has another commit, as nobody but the remote is asked for one.
    assert!(is_copy(&|_| {}));
    assert!(
        is_copy(&|folder| write(folder, "target/debug/x")),
        "the commit leaves it out"
    );
    for name in ["CLAUDE.md", "src/new.rs", ".claude/settings.local.json", ".gitignore"] {
        assert!(!is_copy(&|folder| write(folder, name)), "{name}");
    }
    assert!(!is_copy(
        &|folder| std::fs::remove_file(folder.join("src/a.rs")).expect("removed")
    ));
    // The folder's own git data says that all is as it was.
    let hidden = |folder: &Path| {
        write(folder, "CLAUDE.md");
        git::git(folder, &["update-index", "--assume-unchanged", "CLAUDE.md"]).expect("hidden");
        write(folder, "src/new.rs");
        std::fs::write(folder.join(".git/info/exclude"), "src/new.rs").expect("written");
    };
    assert!(!is_copy(&hidden));
    // A file that leaves out itself.
    let itself = |folder: &Path| {
        std::fs::create_dir_all(folder.join("more")).expect("a folder");
        std::fs::write(folder.join("more/.gitignore"), "*").expect("written");
        write(folder, "more/read-me.md");
    };
    assert!(!is_copy(&itself));
    std::fs::remove_dir_all(remote).ok();
}

#[test]
fn git_reads_no_settings_of_this_computer() {
    let remote = remote(&[("readme", "x")]);
    let listed = with_copy(&format!("file://{}", remote.display()), |copy| {
        copy.git(&copy.dir, &["config", "--list", "--show-scope"])
    });
    let of_others = |line: &&str| !line.starts_with("command\t") && !line.starts_with("local\t");
    assert_eq!(listed.lines().find(of_others), None);
    std::fs::remove_dir_all(remote).ok();
}

#[test]
fn only_a_known_sign_in_helper_is_passed_on() {
    let global = |key: &str, value: &str| setting(key, value, false);
    let key = "credential.https://github.com.helper";
    let gh = "!/opt/homebrew/bin/gh auth git-credential";
    assert_eq!(global(key, gh), Some(format!("{key}=!gh auth git-credential")));
    assert_eq!(global(key, ""), Some(format!("{key}=")));
    let path = "/usr/local/bin/git-credential-manager";
    assert_eq!(
        global("credential.helper", path).as_deref(),
        Some("credential.helper=manager")
    );
    for other in [
        "!run-me",
        "/tmp/run-me",
        "!run-me; gh auth git-credential x",
        "!x && gh auth git-credential",
    ] {
        let said = global("credential.helper", other);
        assert!(
            said.is_none() || said.as_deref() == Some("credential.helper=!gh auth git-credential"),
            "{said:?}"
        );
    }
    for key in ["http.proxy", "http.sslcainfo"] {
        assert_eq!(global(key, "x"), None, "{key}");
        assert_eq!(setting(key, "x", true), Some(format!("{key}=x")));
    }
}

#[cfg(unix)]
#[test]
fn the_copies_folder_is_the_persons_only() {
    use std::os::unix::fs::PermissionsExt;
    let own = tempfile::tempdir().expect("a folder");
    let remote = remote(&[("readme", "x")]);
    let copies = own.path().join("copies");
    let path = std::env::var("PATH").unwrap_or_default();
    let copy = Copy::of(&format!("file://{}", remote.display()), &copies, &path, COMPARE);
    assert!(copy.is_ok());
    let mode = std::fs::metadata(&copies).expect("there").permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // Another folder behind a link in its place is not used.
    let link = own.path().join("link");
    std::os::unix::fs::symlink(&copies, &link).expect("a link");
    assert!(Copy::of("file:///x", &link, &path, COMPARE).is_err());
    std::fs::remove_dir_all(remote).ok();
}
