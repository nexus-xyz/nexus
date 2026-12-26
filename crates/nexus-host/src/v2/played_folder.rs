//! The folder of a session a test plays, as a scenario describes it.

use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::conformance::{FileGit, SetupWorkspace};

pub(super) fn git(folder: &Path, args: &[&str]) {
    let ran = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output();
    let ran = ran.expect("git");
    assert!(
        ran.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

pub(super) fn write(folder: &Path, path: &str, content: impl AsRef<[u8]>) {
    let file = folder.join(path);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
    std::fs::write(file, content).expect("a file");
}

fn link(target: &str, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).expect("a link");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, at).expect("a link");
}

fn in_repository(path: &str, repository: &str) -> bool {
    path.strip_prefix(repository).is_some_and(|rest| rest.starts_with('/'))
}

pub(super) fn make(folder: &Path, setup: &SetupWorkspace) {
    std::fs::create_dir_all(folder).expect("a folder");
    for name in &setup.repositories {
        // As a folder of its own.
        let inside = |path: &String| in_repository(path, name).then(|| path[name.len() + 1..].to_owned());
        let files = setup.files.iter();
        let own = SetupWorkspace {
            files: files
                .filter_map(|(path, file)| Some((inside(path)?, file.clone())))
                .collect(),
            ..SetupWorkspace::default()
        };
        make(&folder.join(name), &own);
    }
    for (path, text) in &setup.outside {
        write(folder, path, text);
    }
    // What a scenario puts in a `.git` goes there after git's own work.
    let in_git = |path: &str| path.split('/').any(|name| name == ".git");
    if setup.repository {
        git(folder, &["init", "--quiet", "--initial-branch=main"]);
        for (name, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(folder, &["config", name, value]);
        }
        let mut ignored = String::new();
        for (path, file) in setup.files.iter().filter(|(path, _)| !in_git(path)) {
            match (file.git, &file.was, &file.text) {
                (FileGit::Tracked, Some(was), _) => write(folder, path, was),
                (FileGit::Tracked, None, Some(text)) => write(folder, path, text),
                (FileGit::Ignored, ..) => ignored += &format!("/{path}\n"),
                _ => {}
            }
        }
        write(folder, ".git/info/exclude", ignored);
        for (path, target) in &setup.links {
            link(target, &folder.join(path));
        }
        git(folder, &["add", "--all"]);
        git(folder, &["commit", "--quiet", "--allow-empty", "-m", "Start"]);
    }
    let own = |path: &str| !setup.repositories.iter().any(|name| in_repository(path, name));
    for (path, file) in setup.files.iter().filter(|(path, _)| own(path)) {
        match (&file.text, &file.base64) {
            (Some(text), _) => write(folder, path, text),
            (None, Some(bytes)) => write(folder, path, STANDARD.decode(bytes).expect("base64")),
            (None, None) if folder.join(path).exists() => std::fs::remove_file(folder.join(path)).expect("removed"),
            (None, None) => {}
        }
    }
    if !setup.repository {
        for (path, target) in &setup.links {
            link(target, &folder.join(path));
        }
    }
}
