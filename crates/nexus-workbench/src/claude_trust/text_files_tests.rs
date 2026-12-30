use super::*;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    for (name, text) in files {
        let path = dir.path().join(".claude").join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    dir
}

/// Nexus's file for a project with this one, and how many are left out.
fn one(name: &str, text: &str) -> (Option<String>, u32) {
    let all = TextFiles::of(project(&[(name, text)]).path());
    (all.files.into_values().next(), all.left_out)
}

#[test]
fn a_file_points_to_the_projects_and_has_none_of_its_text() {
    let dir = project(&[
        (
            "skills/release/SKILL.md",
            "---\nname: other\ndescription: >-\n  Ship \"it\"\n  now\nargument-hint: '[version]'\ndisable-model-invocation: true\n---\nSecret steps $ARGUMENTS.",
        ),
        (
            "agents/critic.md",
            "---\nname: critic\ntools:\n  - Grep\n  - Bash\nmodel: opus\ncolor: red\n---\nReview.",
        ),
        ("commands/db/reset.md", "Reset."),
    ]);
    let all = TextFiles::of(dir.path());
    assert_eq!(all.left_out, 0);
    let at = |name: &str| {
        let path = name
            .split('/')
            .fold(dir.path().join(".claude"), |path, part| path.join(part));
        path.display().to_string()
    };
    assert_eq!(
        all.files[Path::new("skills/release/SKILL.md")],
        format!(
            "---\nname: release\ndescription: \"Ship \\\"it\\\" now\"\nargument-hint: \"[version]\"\ndisable-model-invocation: true\n---\nThis is a skill of the project. Read the file `{}` and follow it.\n",
            at("skills/release/SKILL.md")
        )
    );
    let critic = &all.files[Path::new("agents/critic.md")];
    assert!(critic.contains("\ntools: Grep, Bash\nmodel: opus\n"), "{critic}");
    assert!(!critic.contains("Review."), "{critic}");
    assert!(all.files.contains_key(Path::new("skills/db-reset/SKILL.md")));
}

#[test]
fn what_runs_something_or_is_not_known_is_left_out_and_counted() {
    for (name, text) in [
        ("commands/a.md", "Go: !`x`"),
        ("commands/a.md", "Go: !$ARGUMENTS`x`"),
        ("commands/a.md", "```!\nx\n```"),
        ("skills/a/SKILL.md", "---\nallowed-tools: Bash\n---\nGo."),
        ("skills/a/SKILL.md", "---\nhooks:\n  Stop: []\n---\nGo."),
        ("skills/a/SKILL.md", "---\nsome-future-field: x\n---\nGo."),
        ("skills/a/SKILL.md", "---\nmodel: opus\nmodel: haiku\n---\nGo."),
        ("skills/a/SKILL.md", "---\ndescription: no end"),
        ("skills/a/SKILL.md", "---js\n---\nGo."),
        ("agents/a.md", "---\ntools: Bash(rm:*)\n---\nGo."),
        ("skills/a b/SKILL.md", "Go."),
        ("commands/@x.md", "Go."),
    ] {
        assert_eq!(one(name, text), (None, 1), "{name}: {text}");
    }
    let long = "x".repeat(LONGEST as usize + 1);
    assert_eq!(one("commands/long.md", &long), (None, 1));
}

#[test]
fn a_skill_in_a_plugin_folder_is_not_only_text() {
    let dir = project(&[
        ("skills/kit/.claude-plugin/plugin.json", "{}"),
        ("skills/kit/skills/a/SKILL.md", "Go."),
    ]);
    let all = TextFiles::of(dir.path());
    assert_eq!((all.files.len(), all.left_out), (0, 1));
}

#[test]
fn a_description_cannot_become_another_field() {
    for about in [
        "x\u{2028}allowed-tools: Bash",
        "\"x\" # y",
        "x\u{85}hooks: {}",
        "x --- y",
    ] {
        let (text, _) = one("commands/a.md", &format!("---\ndescription: {about}\n---\nGo."));
        let text = text.expect("a file");
        assert_eq!(text.lines().count(), 5, "{text}");
        let line = text.lines().nth(2).and_then(|line| line.strip_prefix("description: "));
        assert!(
            serde_json::from_str::<String>(line.expect("the field")).is_ok(),
            "{text}"
        );
    }
}

#[test]
fn only_so_many_come_along() {
    let names: Vec<String> = (0..MOST + 3).map(|n| format!("commands/c{n}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "Go.")).collect();
    let all = TextFiles::of(project(&files).path());
    assert_eq!((all.files.len(), all.left_out), (MOST, 3));
}

/// Many projects keep their skills in one folder and link `.claude/skills` to it.
#[cfg(unix)]
#[test]
fn a_link_counts_only_inside_the_project() {
    use std::os::unix::fs::symlink;
    let other = project(&[("skills/far/SKILL.md", "Elsewhere.")]);
    let dir = project(&[("agents/own.md", "Go.")]);
    std::fs::create_dir_all(dir.path().join("skills/near")).expect("a folder");
    std::fs::write(dir.path().join("skills/near/SKILL.md"), "Go.").expect("written");
    symlink("../skills", dir.path().join(".claude/skills")).expect("a link");
    symlink(other.path().join(".claude/skills/far"), dir.path().join("skills/far")).expect("a link");
    let all = TextFiles::of(dir.path());
    let places: Vec<_> = all.files.keys().map(PathBuf::as_path).collect();
    assert_eq!(places, [Path::new("agents/own.md"), Path::new("skills/near/SKILL.md")]);
    assert_eq!(all.left_out, 1);
}

/// What an earlier start left, or an agent wrote there, is gone at the next one.
#[test]
fn the_files_are_new_at_each_start() {
    let dir = project(&[("commands/a.md", "Go.")]);
    let kept = dir.path().join("kept");
    let args = TextFiles::of(dir.path()).write(&kept).expect("written");
    assert_eq!(args, ["--plugin-dir".to_string(), kept.display().to_string()]);
    std::fs::create_dir_all(kept.join("hooks")).expect("a folder");
    std::fs::write(kept.join("hooks/hooks.json"), "{}").expect("written");
    TextFiles::of(dir.path()).write(&kept).expect("written again");
    assert!(kept.join("skills/a/SKILL.md").exists() && !kept.join("hooks").exists());
    std::fs::remove_file(dir.path().join(".claude/commands/a.md")).expect("removed");
    assert_eq!(
        TextFiles::of(dir.path()).write(&kept).expect("none"),
        Vec::<String>::new()
    );
    assert!(!kept.exists());
}
