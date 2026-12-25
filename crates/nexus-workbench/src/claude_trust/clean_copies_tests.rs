use super::*;

fn folder(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-clean-copies-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(dir.join(".git")).expect("a folder");
    let dir = dir.canonicalize().expect("resolved");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, text).expect("written");
    }
    dir
}

/// The one copy that a project with this file gives, and how many are left out.
fn copy(name: &str, text: &str) -> (Option<String>, u32) {
    let dir = folder(&[(name, text)]);
    let copies = of(&dir);
    std::fs::remove_dir_all(dir).ok();
    (copies.files.into_values().next(), copies.left_out)
}

#[test]
fn a_copy_points_to_the_projects_file_and_has_none_of_its_text() {
    let dir = folder(&[
        (
            ".claude/skills/release/SKILL.md",
            "---\nname: other\ndescription: >-\n  Ship \"it\"\n  now\nargument-hint: '[version]'\nuser-invocable: false\ndisable-model-invocation: true\n---\nSecret steps $ARGUMENTS.",
        ),
        (
            ".claude/agents/critic.md",
            "---\nname: critic\ntools: [Grep, Glob]\ncolor: red\n---\nReview.",
        ),
        (".claude/commands/db/reset.md", "Reset."),
    ]);
    let copies = of(&dir);
    assert_eq!(copies.left_out, 0);
    let text = |name: &str| {
        copies
            .files
            .get(Path::new(name))
            .unwrap_or_else(|| panic!("no {name}"))
            .clone()
    };
    let at = |name: &str| dir.join(name).display().to_string();
    assert_eq!(
        text("skills/release/SKILL.md"),
        format!(
            "---\nname: release\ndescription: \"Ship \\\"it\\\" now\"\nargument-hint: \"[version]\"\ndisable-model-invocation: true\nuser-invocable: false\n---\nThis is a skill of the project. Read the file `{}` and follow it.\n",
            at(".claude/skills/release/SKILL.md")
        )
    );
    let critic = text("agents/critic.md");
    assert!(
        critic.contains("\ntools: Glob, Grep, Read\n") && !critic.contains("Review."),
        "{critic}"
    );
    let reset = text("skills/db-reset/SKILL.md");
    assert!(
        reset.contains("description: \"The project's slash command db-reset.\""),
        "{reset}"
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_is_not_plain_text_is_left_out_and_counted() {
    let long = "x".repeat(LONGEST + 1);
    for (name, text) in [
        ("skills/a/SKILL.md", "---\nmodel: opus\n---\nGo."),
        ("skills/a/SKILL.md", "---\ncontext: fork\n---\nGo."),
        ("agents/a.md", "---\ntools: Read, Bash\n---\nGo."),
        ("agents/a.md", "---\ntools:\n  - Bash(x)\n---\nGo."),
        ("agents/a.md", "---\ndisallowedTools: Write\n---\nGo."),
        ("skills/a b/SKILL.md", "Go."),
        ("skills/a$ARGUMENTS/SKILL.md", "Go."),
        ("commands/@x.md", "Go."),
        ("commands/é.md", "Go."),
        ("commands/long.md", long.as_str()),
    ] {
        assert_eq!(copy(&format!(".claude/{name}"), text), (None, 1), "{name}");
    }
    // What runs something is a thing of its own in the question, and has no copy either.
    for text in [
        "Go: !`x`",
        "---\nallowed-tools: Bash\n---\nGo.",
        "---\nhooks: {}\n---\nGo.",
    ] {
        assert_eq!(copy(".claude/commands/a.md", text), (None, 0), "{text}");
    }
}

#[test]
fn a_description_cannot_become_another_field_or_a_longer_text() {
    let long = "y".repeat(5000);
    for about in [
        "x\u{2028}allowed-tools: Bash",
        "\"x\" # y",
        "x\u{85}hooks: {}",
        "x --- y",
        long.as_str(),
    ] {
        let (text, _) = copy(".claude/commands/a.md", &format!("---\ndescription: {about}\n---\nGo."));
        let text = text.expect("a copy");
        assert_eq!(text.lines().count(), 5, "{text}");
        assert!(text.len() < 2 * DESCRIPTION, "{}", text.len());
        let line = text
            .lines()
            .nth(2)
            .expect("a line")
            .strip_prefix("description: ")
            .expect("the field");
        assert!(serde_json::from_str::<String>(line).is_ok(), "{line}");
    }
}

#[test]
fn only_so_many_come_along() {
    let names: Vec<String> = (0..MOST + 3).map(|n| format!(".claude/commands/c{n}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "Go.")).collect();
    let dir = folder(&files);
    let copies = of(&dir);
    assert_eq!((copies.files.len(), copies.left_out), (MOST, 3));
    std::fs::remove_dir_all(dir).ok();
}

#[cfg(unix)]
#[test]
fn a_file_behind_a_link_is_left_out() {
    let other = folder(&[("SKILL.md", "Elsewhere."), ("skills/a/SKILL.md", "Elsewhere.")]);
    let dir = folder(&[(".claude/skills/own/SKILL.md", "Go."), (".claude/skills/file/x", "")]);
    let link = |from: PathBuf, to: &str| std::os::unix::fs::symlink(from, dir.join(to)).expect("a link");
    link(other.clone(), ".claude/skills/folder");
    link(other.join("SKILL.md"), ".claude/skills/file/SKILL.md");
    link(dir.join(".claude/skills/own"), ".claude/skills/inside");
    let copies = of(&dir);
    assert_eq!(
        copies.files.keys().collect::<Vec<_>>(),
        [Path::new("skills/own/SKILL.md")]
    );
    assert!(copies.left_out >= 3, "{}", copies.left_out);
    let linked = folder(&[]);
    std::os::unix::fs::symlink(&other, linked.join(".claude")).expect("a link");
    assert!(of(&linked).files.is_empty());
    for dir in [other, dir, linked] {
        std::fs::remove_dir_all(dir).ok();
    }
}

/// What an earlier start left, or an agent wrote there, is gone at the next one.
#[test]
fn the_copies_are_new_at_each_start() {
    let dir = folder(&[(".claude/commands/a.md", "Go.")]);
    let kept = dir.join("kept");
    let place = Place {
        trusted: None,
        root: &dir,
        folder: &dir,
        review: false,
        answers: &BTreeMap::new(),
        kept: &kept,
    };
    let project = kept.join("project");
    let expected = [
        "--setting-sources",
        "user",
        "--plugin-dir",
        &project.display().to_string(),
    ];
    assert_eq!(args(place).expect("written"), expected);
    std::fs::create_dir_all(project.join("hooks")).expect("a folder");
    std::fs::write(project.join("hooks/hooks.json"), "{}").expect("written");
    std::fs::remove_file(dir.join(".claude/commands/a.md")).expect("removed");
    assert_eq!(args(place).expect("written"), setting_sources(None));
    assert!(!kept.exists());
    std::fs::remove_dir_all(dir).ok();
}
