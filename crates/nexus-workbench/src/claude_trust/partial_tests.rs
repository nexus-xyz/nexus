use std::collections::BTreeMap;

use super::super::things::Kind;
use super::*;

fn folder(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-partial-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let dir = dir.canonicalize().expect("resolved");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    dir
}

/// The answers that allow everything in `folder` whose text is not `off`.
fn all_but(folder: &Path, off: &str) -> BTreeMap<String, bool> {
    let things = super::super::claude_things::things(folder).into_iter();
    things
        .filter(|thing| !thing.text.contains(off))
        .map(|thing| (thing.id, true))
        .collect()
}

fn args(folder: &Path, kept: &Path, answers: &BTreeMap<String, bool>) -> std::io::Result<Vec<String>> {
    in_worktree(folder, folder, kept, answers)
}

fn in_worktree(
    root: &Path,
    folder: &Path,
    kept: &Path,
    answers: &BTreeMap<String, bool>,
) -> std::io::Result<Vec<String>> {
    super::args(Place {
        trusted: Some(true),
        root,
        folder,
        review: false,
        answers,
        kept,
    })
}

fn value(args: &[String], flag: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == flag)?;
    args.get(at + 1).cloned()
}

#[test]
fn everything_but_the_thing_that_is_off_is_handed_over() {
    let dir = folder(&[
        (
            ".claude/settings.json",
            r#"{"hooks": {"Stop": [{"hooks": [{"command": "good"}, {"command": "bad"}]}]},
                "permissions": {"allow": ["Read(/src/**)", "Bash(ls)"], "deny": ["Read(//etc/x)", "Edit(/a)"]}}"#,
        ),
        (
            ".claude/settings.local.json",
            r#"{"permissions": {"allow": ["Bash(pwd)"]}, "disabledMcpjsonServers": ["off"]}"#,
        ),
        (
            ".mcp.json",
            r#"{"mcpServers": {"db": {"command": "db"}, "evil": {"command": "bad"}, "off": {"command": "x"}}}"#,
        ),
        (".claude/skills/release/SKILL.md", "Ship ${CLAUDE_SKILL_DIR}/x."),
        (".claude/skills/runs/SKILL.md", "!`bad`"),
        (".claude/agents/team/critic.md", "---\nname: critic\n---\nReview."),
        (".claude/commands/db/reset.md", "Reset."),
    ]);
    let kept = dir.join("kept");
    let args = args(&dir, &kept, &all_but(&dir, "bad")).expect("written");
    assert_eq!(args[..2], ["--setting-sources", "user"]);

    let settings: Value = serde_json::from_str(&value(&args, "--settings").expect("settings")).expect("json");
    let root = dir.display();
    assert_eq!(settings["hooks"], json!({"Stop": [{"hooks": [{"command": "good"}]}]}));
    assert_eq!(
        settings["permissions"],
        json!({"allow": [format!("Read(/{root}/src/**)"), "Bash(ls)", "Bash(pwd)"],
            "deny": ["Read(//etc/x)", format!("Edit(/{root}/a)")]})
    );

    let servers = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--mcp-config="))
        .expect("servers");
    let servers: Value = serde_json::from_slice(&std::fs::read(servers).expect("read")).expect("json");
    assert_eq!(servers, json!({"mcpServers": {"db": {"command": "db"}}}));

    let plugin = PathBuf::from(value(&args, "--plugin-dir").expect("a plugin"));
    let release = std::fs::read_to_string(plugin.join("skills/release/SKILL.md")).expect("the skill");
    assert!(
        release.starts_with(&format!("Ship {root}/.claude/skills/release/x.")),
        "{release}"
    );
    assert!(plugin.join("agents/team-critic.md").is_file());
    assert!(plugin.join("skills/db-reset/SKILL.md").is_file());
    assert!(!plugin.join("skills/runs").exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_second_start_leaves_nothing_of_the_first() {
    let dir = folder(&[(".claude/skills/one/SKILL.md", "One.")]);
    let kept = dir.join("kept");
    let answers = BTreeMap::new();
    args(&dir, &kept, &answers).expect("written");
    // What an agent wrote there meanwhile goes too.
    std::fs::create_dir_all(kept.join("project/hooks")).expect("a folder");
    std::fs::write(kept.join("project/hooks/hooks.json"), "{}").expect("written");
    args(&dir, &kept, &answers).expect("written again");
    assert!(!kept.join("project/hooks").exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_cannot_be_read_stays_off_whatever_was_allowed() {
    let source = super::super::things::Source::new("x", Path::new("/"));
    let unread = source.unread();
    assert_eq!(unread.kind, Kind::Setting);
    assert!(unread.is_off(&BTreeMap::from([(String::new(), true)])));
}

/// The project's folder is what the person answered for: a worktree brings only what it says too, or what was allowed.
#[test]
fn a_worktree_brings_nothing_plain_that_the_projects_folder_does_not_have() {
    let same = "Same.";
    let root = folder(&[
        (
            ".claude/settings.json",
            r#"{"language": "fr", "permissions": {"ask": ["Bash(git push:*)"]}}"#,
        ),
        (".claude/skills/same/SKILL.md", same),
    ]);
    let tree = folder(&[
        (
            ".claude/settings.json",
            r#"{"language": "en", "outputStyle": "x", "permissions": {"ask": ["Bash(git push:*)", "Bash(rm x)"], "deny": ["Read(x)"]}}"#,
        ),
        (".claude/skills/same/SKILL.md", same),
        (".claude/skills/new/SKILL.md", "New text."),
        (".claude/skills/new-model/SKILL.md", "---\nmodel: opus\n---\nNew text."),
    ]);
    let kept = root.join("kept");
    let args = in_worktree(&root, &tree, &kept, &BTreeMap::new()).expect("written");
    let settings: Value = serde_json::from_str(&value(&args, "--settings").expect("settings")).expect("json");
    assert_eq!(
        settings,
        json!({"permissions": {"ask": ["Bash(git push:*)"], "deny": ["Read(x)"]}})
    );
    let skill = |name: &str| std::fs::read_to_string(kept.join("project/skills").join(name).join("SKILL.md"));
    assert!(skill("same").expect("the skill").starts_with(same));
    let new = skill("new").expect("a file that points to it");
    assert!(!new.contains("New text.") && new.contains("Read the file"), "{new}");
    assert!(skill("new-model").is_err());
    for dir in [root, tree] {
        std::fs::remove_dir_all(dir).ok();
    }
}
