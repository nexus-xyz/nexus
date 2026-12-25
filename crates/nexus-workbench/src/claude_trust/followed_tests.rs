use serde_json::json;

use super::super::things::{Source, Thing};
use super::*;

fn folder(files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-followed-{}", uuid::Uuid::new_v4().simple()));
    for name in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, "one").expect("written");
    }
    dir.canonicalize().expect("resolved")
}

fn hook(folder: &Path, command: &Value) -> Thing {
    Source::new("f", folder).thing(Kind::Hook, "x", command)
}

/// Whether a change of `file` makes another thing of `command`.
fn follows(command: &Value, folder: &Path, file: &str) -> bool {
    let before = hook(folder, command).id;
    std::fs::write(folder.join(file), "two").expect("written");
    let after = hook(folder, command).id;
    std::fs::write(folder.join(file), "one").expect("written");
    before != after
}

#[test]
fn a_changed_script_is_another_thing_however_the_command_names_it() {
    let dir = folder(&[".git/HEAD", "h/x.sh", "h/y.js", "h/z/index.js", "h/m.py", "other/w.sh"]);
    for (command, file) in [
        (r#""$(git rev-parse --show-toplevel)"/h/x.sh"#, "h/x.sh"),
        ("$(pwd)/h/x.sh", "h/x.sh"),
        ("$PWD/h/x.sh", "h/x.sh"),
        (r#""${CLAUDE_PROJECT_DIR:-$PWD}/h/x.sh""#, "h/x.sh"),
        (r"%CLAUDE_PROJECT_DIR%\h\x.sh", "h/x.sh"),
        (r#"pwsh -File "$env:CLAUDE_PROJECT_DIR\h\x.sh""#, "h/x.sh"),
        ("cd h && ./x.sh", "h/x.sh"),
        ("cd h && node y", "h/y.js"),
        ("D=h; bash $D/x.sh", "h/x.sh"),
        ("bash ${ROOT%/}/h/x.sh", "h/x.sh"),
        ("node h/y", "h/y.js"),
        ("node h/z", "h/z/index.js"),
        ("python3 -m h.m", "h/m.py"),
        (r#"bash -c "cd h; sh ./x.sh""#, "h/x.sh"),
    ] {
        assert!(follows(&json!(command), &dir, file), "{command}");
        assert!(!follows(&json!(command), &dir, "other/w.sh"), "{command}: another file");
    }
    for server in [
        json!({"command": "node", "args": ["y"], "cwd": "h"}),
        json!({"command": ["node", "h/y"]}),
    ] {
        assert!(follows(&server, &dir, "h/y.js"), "{server}");
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_command_that_cannot_be_followed_brings_the_hooks_folder() {
    let dir = folder(&[".git/HEAD", ".claude/hooks/lib/a.sh", "sub/x"]);
    assert!(follows(&json!("eval $RUN"), &dir, ".claude/hooks/lib/a.sh"));
    assert!(follows(
        &json!("cd .. && ./gone.sh"),
        &dir.join("sub"),
        "../.claude/hooks/lib/a.sh"
    ));
    for followed in [
        "npm test",
        "npx -y @scope/server",
        "/usr/bin/true",
        "curl https://x/y.sh",
    ] {
        assert!(!follows(&json!(followed), &dir, ".claude/hooks/lib/a.sh"), "{followed}");
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn only_a_command_that_runs_no_other_file_is_covered() {
    let hook = |command: &str| {
        covers_all(
            Kind::Hook,
            &json!(["Stop", {}, {"type": "command", "command": command}]),
        )
    };
    let rule = |rule: &str| covers_all(Kind::Allow, &json!(["permissions.allow", rule]));
    for covered in ["echo done", "echo a; exit 2"] {
        assert!(hook(covered), "{covered}");
    }
    for open in [
        "npm run x",
        "make",
        "./x.sh",
        "echo a && npm test",
        "echo a\nnpm test",
        "echo $(npm test)",
        "echo a > .git/hooks/x",
        "PATH=. ls",
        "",
    ] {
        assert!(!hook(open), "{open}");
    }
    assert!(rule("WebSearch") && rule("Read(src/**)") && rule("Bash(echo:*)"));
    assert!(!rule("Bash(npm run x)") && !rule("Bash") && !rule("Bash(*)") && !rule("Future(x)"));
    let server = |server: Value| covers_all(Kind::Server, &json!(["s", server]));
    assert!(server(json!({"type": "http", "url": "https://x"})));
    assert!(!server(json!({"url": "https://x", "headersHelper": "./x"})));
    assert!(!server(json!({"command": "echo"})));
    assert!(!covers_all(Kind::Setting, &json!(["env.PATH", "./bin"])));
    assert!(!covers_all(Kind::Skill, &json!(["echo", "digest"])));
}

#[test]
fn a_script_above_the_projects_folder_counts_too() {
    let dir = folder(&[".git/HEAD", "h/x.sh", "sub/readme"]);
    let command = json!("$(git rev-parse --show-toplevel)/h/x.sh");
    assert_eq!(hook(&dir.join("sub"), &command).names, ["../h/x.sh"]);
    std::fs::remove_dir_all(dir).ok();
}
