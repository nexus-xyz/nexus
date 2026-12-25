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
            r#"{"permission": {"bash": "deny", "edit": "deny"}, "instructions": ["x.md", "docs/**/*.md"],
                "agent": {"r": {"prompt": "Review.", "mode": "subagent"}}}"#,
        ),
        (".git/HEAD", "ref: refs/heads/main"),
        ("x.md", "Text"),
        (".opencode/agent/a.md", "---\ndescription: x\n---\nText"),
        (".opencode/skill/s/SKILL.md", "Text"),
        (".opencode/skill/s/run.sh", "echo"),
    ]);
    assert_eq!(things(&dir), Vec::new());
    std::fs::remove_dir_all(dir).ok();
}

/// Each of these replaces a rule of the person's own config, which can be stricter.
#[test]
fn a_permission_is_plain_only_when_it_refuses() {
    for (permission, plain) in [
        (r#""deny""#, true),
        (r#"{"bash": "deny"}"#, true),
        (r#""ask""#, false),
        (r#"{"bash": "ask"}"#, false),
        (r#"{"bash": {"*": "ask"}}"#, false),
        (r#"{"bash": {"rm *": "deny"}}"#, false),
        (r#"{"bash": {}}"#, false),
    ] {
        let text = format!(r#"{{"permission": {permission}}}"#);
        let dir = folder(&[("opencode.json", text.as_str())]);
        assert_eq!(things(&dir).is_empty(), plain, "{permission}");
        std::fs::remove_dir_all(dir).ok();
    }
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

#[test]
fn a_plugin_is_found_below_a_folder_named_tools() {
    let outer = folder(&[
        ("tools/repo/.git/HEAD", "ref: refs/heads/main"),
        ("tools/repo/.opencode/plugin/p.ts", "x"),
        ("tools/repo/sub/x", ""),
    ]);
    let things = things(&outer.join("tools/repo/sub"));
    assert_eq!(plugins(&things).count(), 1);
    std::fs::remove_dir_all(outer).ok();
}

#[test]
fn instructions_are_text_only_from_inside_the_repository() {
    let texts = |entries: &str, git: bool| -> Vec<String> {
        let config = format!(r#"{{"instructions": {entries}}}"#);
        let mut files = vec![("sub/opencode.json", config.as_str()), ("docs/x.md", "Text")];
        files.extend(git.then_some((".git/HEAD", "ref: refs/heads/main")));
        let dir = folder(&files);
        let found = things(&dir.join("sub")).into_iter().map(|thing| thing.text).collect();
        std::fs::remove_dir_all(dir).ok();
        found
    };
    assert_eq!(
        texts(r#"["docs/x.md", "./docs/*.md", "gone.md"]"#, true),
        Vec::<String>::new()
    );
    for entry in [
        "https://example.com/x.md",
        "/etc/x.md",
        "~/x.md",
        "../x.md",
        "docs/../../x.md",
        "docs/{env:X}.md",
        "{file:./x}",
    ] {
        let found = texts(&format!(r#"["docs/x.md", "{entry}"]"#), true);
        assert_eq!(found.len(), 1, "{entry}");
        assert!(found[0].contains(entry), "{found:?}");
    }
    // With no repository around it, OpenCode looks in every folder above it.
    assert_eq!(texts(r#"["docs/x.md"]"#, false).len(), 1);
}

#[cfg(unix)]
#[test]
fn instructions_through_a_link_out_of_the_repository_are_a_thing() {
    let outside = folder(&[("x.md", "Text")]);
    for (link, entry) in [("x.md", "x.md"), ("docs/a.md", "docs/*.md"), ("d", "d/*.md")] {
        let config = format!(r#"{{"instructions": ["{entry}"]}}"#);
        let dir = folder(&[
            (".git/HEAD", "ref: refs/heads/main"),
            ("docs/own.md", "Text"),
            ("opencode.json", &config),
        ]);
        let to = if link == "d" {
            outside.clone()
        } else {
            outside.join("x.md")
        };
        std::os::unix::fs::symlink(to, dir.join(link)).expect("a link");
        assert_eq!(things(&dir).len(), 1, "{entry}");
        std::fs::remove_dir_all(dir).ok();
    }
    std::fs::remove_dir_all(outside).ok();
}

#[test]
fn a_config_that_is_filled_in_is_a_thing_with_the_file_it_takes() {
    for (config, count) in [
        (r#"{"theme": "{file:../part.txt}"}"#, 1),
        (r#"{"username": "{env:HOME}"}"#, 1),
        (
            r#"{"agent": {"r": {"prompt": "{file:../part.txt}"}, "s": {"prompt": "Plain."}}}"#,
            1,
        ),
        (r#"{"command": {"c": {"template": "{env:X}"}}}"#, 1),
        // It goes over the end of its text, so the config is another one than it seems.
        (r#"{"theme": "{env:X", "username": "}"}"#, 1),
        ("// A comment.\n{\"theme\": \"{file:../part.txt}\"}", 1),
    ] {
        let dir = folder(&[(".opencode/opencode.json", config), ("part.txt", "one")]);
        let before = things(&dir);
        assert_eq!(before.len(), count, "{config}");
        std::fs::write(dir.join("part.txt"), "two").expect("written");
        let takes = config.contains("{file:");
        assert_eq!(things(&dir)[0].id != before[0].id, takes, "{config}");
        assert_eq!(
            before[0].text.contains("takes in the content of ../part.txt"),
            takes,
            "{before:?}"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}

#[test]
fn a_model_or_a_package_of_another_place_is_a_thing() {
    for (file, text) in [
        ("opencode.json", r#"{"model": "x/y"}"#),
        ("opencode.json", r#"{"small_model": "x/y"}"#),
        ("opencode.json", r#"{"default_agent": "x"}"#),
        (".opencode/agent/a.md", "---\nmodel: x/y\n---\nText"),
        (".opencode/agent/a.md", "---js\ndescription: 1\n---\nText"),
        (
            ".opencode/package.json",
            r#"{"dependencies": {"@opencode-ai/plugin": "file:./x"}}"#,
        ),
    ] {
        let dir = folder(&[(file, text)]);
        assert_eq!(things(&dir).len(), 1, "{text}");
        std::fs::remove_dir_all(dir).ok();
    }
}

/// OpenCode reads an agent below a folder with any name.
#[test]
fn an_agent_below_a_folder_that_opencode_makes_itself_is_seen() {
    let text = "---\nmode: primary\npermission:\n  bash: allow\n---\nx\n";
    for name in [
        "agent/node_modules/a.md",
        "agent/bun.lock/a.md",
        "skill/node_modules/a/SKILL.md",
    ] {
        let dir = folder(&[(&format!(".opencode/{name}"), text)]);
        assert_eq!(things(&dir).len(), 1, "{name}");
        std::fs::remove_dir_all(dir).ok();
    }
}

#[test]
fn a_plugin_folder_counts_in_any_spelling() {
    let dir = folder(&[(".opencode/Plugin/x.ts", "x")]);
    assert_eq!(plugins(&things(&dir)).count(), 1);
    std::fs::remove_dir_all(dir).ok();
}
