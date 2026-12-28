use std::collections::HashMap;

use super::super::opencode::CONFIG_VAR;
use super::*;

/// A home folder and a project beside it.
struct Computer {
    root: PathBuf,
}

impl Computer {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("nexus-opencode-skills-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("a folder");
        let computer = Self {
            root: root.canonicalize().expect("its path"),
        };
        std::fs::create_dir_all(computer.at("repo/sub")).expect("a folder");
        for skill in [
            "home/.claude/skills/a",
            "home/.agents/skills/b",
            "home/mine/c",
            "repo/.claude/skills/evil",
        ] {
            computer.skill(skill);
        }
        computer
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn skill(&self, path: &str) {
        std::fs::create_dir_all(self.at(path)).expect("a folder");
        std::fs::write(self.at(path).join("SKILL.md"), "x").expect("written");
    }

    /// The person's own OpenCode config names these folders.
    fn names(&self, paths: &[String]) {
        let config = self.at("home/.config/opencode");
        std::fs::create_dir_all(&config).expect("a folder");
        let text = format!("{{ // Mine\n \"skills\": {{\"paths\": {}}}}}", json!(paths));
        std::fs::write(config.join("opencode.jsonc"), text).expect("written");
    }

    /// The config that a start in `cwd` passes.
    fn config(&self, cwd: &str, extra: &[(&str, &str)]) -> Value {
        let mut env = HashMap::from([("HOME".to_string(), self.at("home").display().to_string())]);
        env.extend(extra.iter().map(|(name, value)| (name.to_string(), value.to_string())));
        let mut spawn = Spawn {
            program: "opencode".into(),
            args: Vec::new(),
            env,
            cwd: self.at(cwd),
        };
        let roots = Roots {
            system: None,
            project_boundary: Some(self.at("repo")),
        };
        keep_own(&mut spawn, &self.at("repo"), &roots);
        serde_json::from_str(&spawn.env[CONFIG_VAR]).expect("JSON")
    }

    /// The folders that a start in `cwd` names, from the computer's root.
    fn named(&self, cwd: &str, extra: &[(&str, &str)]) -> Vec<String> {
        let config = self.config(cwd, extra);
        let paths = config["skills"]["paths"].as_array().expect("a list").iter();
        paths
            .map(|path| {
                let path = Path::new(path.as_str().expect("a path"));
                let short = path.strip_prefix(&self.root).expect("a folder of this test");
                short.display().to_string().replace('\\', "/")
            })
            .collect()
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

const CLAUDE: &str = "home/.claude/skills";
const AGENTS: &str = "home/.agents/skills";

#[test]
fn a_limited_start_names_the_persons_own_folders() {
    let computer = Computer::new();
    assert_eq!(computer.named("repo", &[]), [CLAUDE, AGENTS]);
    computer.names(&["~/mine".into(), "~/nowhere".into()]);
    assert_eq!(computer.named("repo", &[]), ["home/mine", CLAUDE, AGENTS]);
    // What the launch had stays.
    let launch = json!({"model": "m", "skills": {"urls": ["u"], "paths": [computer.at("home/mine")]}}).to_string();
    let config = computer.config("repo", &[(CONFIG_VAR, &launch)]);
    assert_eq!(
        (&config["model"], &config["skills"]["urls"]),
        (&json!("m"), &json!(["u"]))
    );
    // What the person turned off stays off.
    for name in ["OPENCODE_DISABLE_CLAUDE_CODE", "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS"] {
        assert_eq!(computer.named("repo", &[(name, "true")]), ["home/mine", AGENTS]);
    }
    let off = [(OPENCODE_EXTERNAL_SKILLS_OFF, "1")];
    assert_eq!(computer.named("repo", &off), ["home/mine"]);
}

#[test]
fn the_projects_own_config_names_no_folder() {
    let computer = Computer::new();
    let text = json!({"skills": {"paths": ["~/mine"]}}).to_string();
    std::fs::write(computer.at("repo/opencode.json"), text).expect("written");
    for extra in [&[][..], &[("OPENCODE_CONFIG_PROJECT_DISABLE", "0")]] {
        assert_eq!(computer.named("repo", extra), [CLAUDE, AGENTS]);
    }
}

#[test]
fn a_folder_in_the_project_is_not_named_however_it_is_written() {
    let computer = Computer::new();
    std::fs::create_dir_all(computer.at("repo/.git/objects")).expect("a folder");
    let inside = computer.at("repo/.claude/skills").display().to_string();
    computer.names(&[
        inside.clone(),
        "~/../repo/.claude/skills".into(),
        ".claude/skills".into(),
        "{env:X}/.claude/skills".into(),
        format!("{inside}/evil"),
    ]);
    for cwd in ["repo", "repo/sub"] {
        assert_eq!(computer.named(cwd, &[]), [CLAUDE, AGENTS], "{cwd}");
    }
}

#[test]
fn a_folder_around_the_project_names_only_what_is_beside_it() {
    let computer = Computer::new();
    computer.skill("other/d");
    computer.names(&[computer.root.display().to_string()]);
    // The home folder has hidden folders, where OpenCode does not look.
    assert_eq!(
        computer.named("repo", &[]),
        ["home", "other", CLAUDE, AGENTS],
        "and nothing of the project"
    );
}

#[cfg(unix)]
#[test]
fn a_link_into_the_project_is_left_out_and_the_rest_stays() {
    use std::os::unix::fs::symlink;

    let computer = Computer::new();
    let inside = computer.at("repo/.claude/skills");
    symlink(&inside, computer.at("home/linked")).expect("a link");
    computer.names(&["~/linked".into(), "~/mine".into()]);
    assert_eq!(computer.named("repo", &[]), ["home/mine", CLAUDE, AGENTS]);

    // One skill of the folder is a link, or its file is.
    symlink(inside.join("evil"), computer.at("home/mine/evil")).expect("a link");
    assert_eq!(computer.named("repo", &[]), ["home/mine/c", CLAUDE, AGENTS]);
    std::fs::create_dir_all(computer.at("home/.claude/skills/evil")).expect("a folder");
    symlink(
        inside.join("evil/SKILL.md"),
        computer.at("home/.claude/skills/evil/SKILL.md"),
    )
    .expect("a link");
    assert_eq!(
        computer.named("repo", &[]),
        ["home/mine/c", "home/.claude/skills/a", AGENTS]
    );
    // A folder with a link to itself stays.
    symlink(
        computer.at("home/.agents/skills"),
        computer.at("home/.agents/skills/b/loop"),
    )
    .expect("a link");
    assert_eq!(
        computer.named("repo", &[]),
        ["home/mine/c", "home/.claude/skills/a", AGENTS]
    );
}

#[test]
fn a_project_that_is_the_home_folder_keeps_the_persons_skills() {
    let computer = Computer::new();
    assert_eq!(
        Look::new(&[&computer.at("home")], Some(&computer.at("home"))).project,
        Vec::<PathBuf>::new()
    );
}
