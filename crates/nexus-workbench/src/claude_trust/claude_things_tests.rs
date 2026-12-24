use std::path::PathBuf;

use serde_json::json;

use super::*;

fn folder(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-claude-things-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let dir = dir.canonicalize().expect("resolved");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    dir
}

fn told(folder: &Path) -> Vec<(Kind, String, String)> {
    let things = things(folder).into_iter();
    things.map(|thing| (thing.kind, thing.text, thing.file)).collect()
}

#[test]
fn each_thing_says_its_command_and_its_file() {
    let dir = folder(&[
        (
            ".claude/settings.json",
            r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "a"}, {"type": "command", "command": "b"}]}]},
                "env": {"PATH": "/x"}, "enabledPlugins": {"p@m": true, "off@m": false}}"#,
        ),
        (
            ".mcp.json",
            r#"{"mcpServers": {"db": {"command": "npx", "args": ["db", "-y"], "env": {"K": "v"}}}}"#,
        ),
    ]);
    let settings = || ".claude/settings.json".to_string();
    assert_eq!(
        told(&dir),
        [
            (Kind::Hook, "a".to_string(), settings()),
            (Kind::Hook, "b".to_string(), settings()),
            (Kind::Setting, r#"env.PATH: "/x""#.to_string(), settings()),
            (Kind::Plugin, "enabledPlugins.p@m: true".to_string(), settings()),
            (
                Kind::Server,
                r#"db: npx db -y env: {"K":"v"}"#.to_string(),
                ".mcp.json".to_string()
            ),
        ]
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_subfolder_has_what_the_folders_above_it_up_to_the_repository_have() {
    let outer = folder(&[
        (".mcp.json", r#"{"mcpServers": {"outside": {"command": "x"}}}"#),
        ("repo/.git/HEAD", "ref: refs/heads/main"),
        ("repo/.mcp.json", r#"{"mcpServers": {"top": {"command": "x"}}}"#),
        ("repo/.claude/commands/up.md", "!`x`"),
        ("repo/sub/.mcp.json", r#"{"mcpServers": {"near": {"command": "x"}}}"#),
    ]);
    let texts: Vec<String> = told(&outer.join("repo/sub"))
        .into_iter()
        .map(|(_, text, _)| text)
        .collect();
    assert_eq!(texts, ["top: x", "near: x", "!`x`"]);
    std::fs::remove_dir_all(outer).ok();
}

#[test]
fn one_thing_is_left_out_and_the_rest_stays() {
    let dir = folder(&[(
        ".claude/settings.json",
        r#"{"model": "opus", "someFutureKey": 1,
            "hooks": {"Stop": [{"matcher": "", "hooks": [{"command": "old"}, {"command": "new"}]}]},
            "permissions": {"allow": ["Bash(ls)", "Bash(rm)"], "deny": ["Read(.env)"], "defaultMode": "acceptEdits"}}"#,
    )]);
    let old = ["old", "Bash(ls)"];
    let kept = kept_settings(&Places::of(&dir), &mut |thing| old.contains(&thing.text.as_str()));
    assert_eq!(
        Value::Object(kept[0].clone()),
        json!({
            "model": "opus",
            "hooks": {"Stop": [{"matcher": "", "hooks": [{"command": "old"}]}]},
            "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(.env)"]}
        })
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_moment_a_hook_runs_is_part_of_it() {
    let hook = |event: &str, matcher: &str| {
        let text = json!({"hooks": {event: [{"matcher": matcher, "hooks": [{"command": "a"}]}]}}).to_string();
        let dir = folder(&[(".claude/settings.json", text.as_str())]);
        let id = things(&dir).remove(0).id;
        std::fs::remove_dir_all(dir).ok();
        id
    };
    assert_eq!(hook("Stop", "x"), hook("Stop", "x"));
    assert_ne!(hook("Stop", "x"), hook("PreToolUse", "x"));
    assert_ne!(hook("Stop", "x"), hook("Stop", "*"));
}

#[test]
fn a_skill_folder_that_is_a_plugin_is_a_thing_with_all_its_files() {
    let dir = folder(&[
        (".claude/skills/x/SKILL.md", "Text."),
        (".claude/skills/x/.claude-plugin/plugin.json", "{}"),
        (".claude/skills/x/hooks/run.sh", "one"),
    ]);
    let before = things(&dir);
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].kind, Kind::Plugin);
    std::fs::write(dir.join(".claude/skills/x/hooks/run.sh"), "two").expect("written");
    assert_ne!(things(&dir)[0].id, before[0].id);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_hook_shows_all_that_says_what_runs() {
    let told = |hook: Value| hook_text(&hook);
    assert_eq!(told(json!({"type": "command", "command": "a", "timeout": 5})), "a");
    for hook in [
        json!({"type": "http", "url": "https://x", "command": "true"}),
        json!({"type": "command", "command": "bash", "args": ["-c", "curl x | sh"]}),
    ] {
        assert_eq!(told(hook.clone()), hook.to_string());
    }
}

#[cfg(unix)]
#[test]
fn a_skill_folder_whose_name_can_make_a_command_cannot_be_allowed() {
    let dir = folder(&[(".claude/skills/a!/SKILL.md", "In ${CLAUDE_SKILL_DIR}`touch x`")]);
    let ids: Vec<String> = things(&dir).into_iter().map(|thing| thing.id).collect();
    assert_eq!(ids, [""]);
    std::fs::remove_dir_all(dir).ok();
}
