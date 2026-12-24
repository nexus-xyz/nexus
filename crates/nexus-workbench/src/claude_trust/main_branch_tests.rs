use std::path::PathBuf;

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

fn on_main(remote: &Path, folder: &Path, below: &str) -> Vec<bool> {
    let agent = SessionAgent::Claude;
    let things = things_of(agent, folder, &folder.join(below));
    let new: Vec<&Thing> = things.iter().collect();
    let address = format!("file://{}", remote.display());
    let path = std::env::var("PATH").unwrap_or_default();
    let main = fetch(agent, &address, Path::new(below), &new, &path).unwrap_or_else(|error| panic!("{error}"));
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
    assert_eq!(exactly(Path::new("a b/[x]*.sh")), "/a\\ b/\\[x\\]\\*.sh");
}

#[test]
fn the_same_question_waits_before_it_is_asked_again() {
    let question = uuid::Uuid::new_v4().to_string();
    assert!(first_in_a_while(question.clone()));
    assert!(!first_in_a_while(question.clone()));
    assert!(first_in_a_while(format!("{question} and one more")));
}
