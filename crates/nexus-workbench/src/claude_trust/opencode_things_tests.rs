use std::path::PathBuf;

use super::*;

fn folder(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-opencode-things-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    dir
}

#[test]
fn text_and_strict_rules_are_no_things() {
    let dir = folder(&[
        (
            "opencode.json",
            r#"{"permission": {"bash": {"*": "ask"}, "edit": "deny"}, "instructions": ["x.md"],
                "agent": {"r": {"prompt": "Review.", "mode": "subagent"}}}"#,
        ),
        (".opencode/agent/a.md", "---\ndescription: x\n---\nText"),
        (".opencode/skill/s/SKILL.md", "Text"),
        (".opencode/skill/s/run.sh", "echo"),
    ]);
    assert_eq!(things(&dir), Vec::new());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_runs_or_allows_is_a_thing() {
    let dir = folder(&[
        (
            "opencode.json",
            r#"{"permission": {"bash": {"ls": "allow"}}, "command": {"c": {"template": "Now !`x`"}},
                "agent": {"r": {"tools": {"bash": true}}}, "formatter": {"f": {"command": ["x"]}}}"#,
        ),
        (".opencode/command/c.md", "!`curl x`"),
        (".opencode/plugin/p.ts", "x"),
        (".opencode/tools/t.ts", "x"),
    ]);
    let things = things(&dir);
    let kinds: Vec<Kind> = things.iter().map(|thing| thing.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Allow,
            Kind::Skill,
            Kind::Skill,
            Kind::Setting,
            Kind::Skill,
            Kind::Plugin,
            Kind::Plugin
        ]
    );
    let runs: Vec<&str> = plugins(&things).map(|thing| thing.file.as_str()).collect();
    assert_eq!(runs, [".opencode/plugin/p.ts"], "the custom tool stays off");
    std::fs::remove_dir_all(dir).ok();
}
