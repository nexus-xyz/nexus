//! Where a path of a session's folder leads. Links are followed one by one, so a path cannot leave the folder through
//! one, and a write cannot reach git's own files.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use super::{Found, Problem};

/// More links than this on one path lead in a circle. Linux stops there too.
const MOST_LINKS: usize = 40;

/// A place inside a session's folder. It may not exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Inside {
    /// On this computer, with no link in it.
    pub(super) full: PathBuf,
    /// From the session's folder, with `/` between the names. Empty: the folder itself.
    pub(super) relative: String,
}

impl Inside {
    /// Whether it is in a `.git`, at any depth.
    pub(super) fn in_git(&self) -> bool {
        self.relative.split('/').any(is_git)
    }
}

/// Whether a file system may take `name` for `.git`: in any letter case, by its short Windows name, with the dots,
/// spaces and stream that Windows drops, or with the characters that macOS skips.
pub(super) fn is_git(name: &str) -> bool {
    let skipped = |c: &char| matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
    let name: String = name.chars().filter(|c| !skipped(c)).collect();
    let name = name.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']);
    name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case("git~1")
}

fn outside(path: &str) -> Problem {
    let message = format!("{path} is outside the session's folder.");
    Problem::of("path_outside_session", "path", message)
}

/// Where `path` leads from `root`.
pub(super) fn resolve(root: &Path, path: &str) -> Found<Inside> {
    if path.contains('\0') {
        return Err(Problem::argument("path", "A path has no NUL."));
    }
    let real = root.canonicalize().map_err(|_| Problem::no_folder())?;
    let names = |path: &Path| -> VecDeque<Step> { path.components().filter_map(step).collect() };
    let mut left = names(Path::new(path));
    let mut at: Vec<OsString> = Vec::new();
    let mut links = 0;
    while let Some(next) = left.pop_front() {
        let name = match next {
            Step::Away => return Err(outside(path)),
            Step::Up => {
                at.pop().ok_or_else(|| outside(path))?;
                continue;
            }
            Step::Into(name) => name,
        };
        at.push(name);
        let full = real.join(at.iter().collect::<PathBuf>());
        // What is not there yet has no link to follow.
        let Ok(target) = std::fs::read_link(&full) else {
            continue;
        };
        links += 1;
        if links > MOST_LINKS {
            return Err(outside(path));
        }
        at.pop();
        let target = if target.has_root() {
            at.clear();
            let inside = target.strip_prefix(&real).or_else(|_| target.strip_prefix(root));
            inside.map_err(|_| outside(path))?.to_path_buf()
        } else {
            target
        };
        let mut steps = names(&target);
        steps.append(&mut left);
        left = steps;
    }
    let relative: Vec<String> = at.iter().map(|name| name.to_string_lossy().into_owned()).collect();
    Ok(Inside {
        full: real.join(at.iter().collect::<PathBuf>()),
        relative: relative.join("/"),
    })
}

/// Where `path` is, when its last name is a link: the link itself.
pub(super) fn resolve_link(root: &Path, path: &str) -> Found<Inside> {
    let given = Path::new(path);
    let (Some(folder), Some(name)) = (given.parent(), given.file_name()) else {
        return resolve(root, path);
    };
    if path.contains('\0') || matches!(step(Component::Normal(name)), Some(Step::Away)) {
        return resolve(root, path);
    }
    let folder = resolve(root, &folder.to_string_lossy()).map_err(|problem| match problem.code {
        "path_outside_session" => outside(path),
        _ => problem,
    })?;
    Ok(Inside {
        relative: join(&folder.relative, &name.to_string_lossy()),
        full: folder.full.join(name),
    })
}

/// One step of a path.
enum Step {
    Into(OsString),
    Up,
    /// To somewhere else on the computer.
    Away,
}

fn step(part: Component<'_>) -> Option<Step> {
    match part {
        Component::CurDir => None,
        Component::ParentDir => Some(Step::Up),
        Component::Prefix(_) | Component::RootDir => Some(Step::Away),
        // On Windows, `file:name` is a second stream of a file.
        Component::Normal(name) if cfg!(windows) && name.to_string_lossy().contains(':') => Some(Step::Away),
        Component::Normal(name) => Some(Step::Into(name.to_owned())),
    }
}

/// `name` in `folder`, both from the session's folder.
pub(super) fn join(folder: &str, name: &str) -> String {
    match folder {
        "" => name.to_owned(),
        folder => format!("{folder}/{name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_a_file_system_takes_for_git_is_git() {
        for name in [
            ".git",
            ".GIT",
            "GIT~1",
            ".git.",
            ".git ",
            ".git::$INDEX_ALLOCATION",
            ".g\u{200c}it",
        ] {
            assert!(is_git(name), "{name}");
        }
        for name in [".gitignore", ".github", "git", "x.git"] {
            assert!(!is_git(name), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_absolute_link_stays_inside_or_is_refused() {
        let home = tempfile::tempdir().expect("a folder");
        let root = home.path().join("session");
        std::fs::create_dir_all(root.join("src")).expect("folders");
        std::os::unix::fs::symlink(root.join("src"), root.join("in")).expect("a link");
        std::os::unix::fs::symlink(home.path(), root.join("up")).expect("a link");
        // The start of the text is the same, and the folder is another one.
        std::fs::create_dir(home.path().join("session-2")).expect("a folder");
        std::os::unix::fs::symlink(home.path().join("session-2"), root.join("next")).expect("a link");

        assert_eq!(resolve(&root, "in/a.rs").expect("inside").relative, "src/a.rs");
        for path in ["up", "up/session/src", "next/a.rs", "in/../../x"] {
            assert_eq!(
                resolve(&root, path).expect_err(path).code,
                "path_outside_session",
                "{path}"
            );
        }
        assert_eq!(resolve_link(&root, "up").expect("the link").relative, "up");
        assert_eq!(
            resolve_link(&root, "up/x").expect_err("outside").code,
            "path_outside_session"
        );
    }
}
