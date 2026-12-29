//! What a session's agent is told about where it works when its project's folder is not a git repository but holds the
//! project's repositories, one folder each: New project and Import in Local mode clone them there. Unless told, the
//! agent sees only a folder that "is not a git repository" and looks no further: it asks for code it has, or clones a
//! repository again. The note names the project and each of its repositories, and goes after the workbench's
//! instructions in the agent's system prompt (Claude Code's `--append-system-prompt-file`, Codex's
//! `developerInstructions`).
//!
//! It names each repository by its folder and its remote, not its branch: the agent switches branches as it works, and
//! a note that stays the same keeps the prompt's file and the agent's prompt cache from one start to the next.

use std::path::Path;

use crate::cloud_setup::Listed;
use crate::orchestra::SERVER;
use crate::{git, pull_link};

/// The most repositories the note names; past it, it says how many more the folder holds.
const MOST: usize = 40;

/// The note for a session of project `name` that works in `folder`. None when `folder` is in a git repository (the
/// agent finds that one itself) or holds none.
///
/// `later` is every repository of the project when a cloud machine fetches them as they are needed
/// ([`crate::cloud_setup::Later`]). The note then names all of them, fetched or not, so it stays the same as they arrive.
pub(crate) fn note(name: &str, folder: &Path, later: &[Listed]) -> Option<String> {
    if git::project_top(folder).is_some() {
        return None;
    }
    let mut repos: Vec<(String, Option<String>)> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| git::is_repo(path))
        .filter_map(|path| {
            let dir = path.file_name()?.to_str()?.to_string();
            let remote = git::remotes(&path)
                .iter()
                .find_map(|remote| pull_link::repo_of_remote(remote));
            Some((dir, remote))
        })
        .collect();
    repos.sort();
    if later.is_empty() {
        return render(name, folder, &repos);
    }
    // A folder someone else put there is named too, beside the project's own.
    repos.retain(|(dir, _)| !later.iter().any(|each| each.folder == *dir));
    Some(render_later(name, folder, later, &repos))
}

/// The note's text on a machine that fetches repositories as they are needed.
fn render_later(name: &str, folder: &Path, later: &[Listed], others: &[(String, Option<String>)]) -> String {
    let project = later.iter().enumerate().map(|(at, each)| {
        let branch = each
            .branch
            .as_deref()
            .map_or_else(|| "default branch".into(), |branch| format!("base branch `{branch}`"));
        let first = if at == 0 { ", already here" } else { "" };
        format!("- `{}/`: {}, {branch}{first}", each.folder, each.repo)
    });
    let others = others.iter().map(|(dir, remote)| match remote {
        Some(remote) => format!("- `{dir}/`: {remote}, already here"),
        None => format!("- `{dir}/`, already here"),
    });
    let mut list: Vec<String> = project.chain(others).collect();
    if list.len() > MOST {
        let more = list.len() - MOST;
        list.truncate(MOST);
        list.push(format!(
            "- and {more} more: `get_repository` with no name lists them all"
        ));
    }
    format!(
        "This session works in the Nexus project \"{name}\". Its folder, `{}`, is not a git repository itself: it \
         holds the project's repositories, each a git checkout in a folder of its own. These are the project's \
         repositories:\n\n{}\n\n\
         Only the first one is sure to be here. The others are fetched when a task needs them. Before you read or \
         change one, call the `get_repository` tool of `{SERVER}` with its folder name: it fetches the repository into \
         its folder on its base branch, installs its dependencies and gives you its instructions. You may call it at \
         any time, also for one that is here. Without that tool, run \
         `git clone --branch <base branch> https://github.com/<owner>/<name>.git <folder>` in the project's folder, \
         and leave out `--branch` for a default branch. Do not ask the person for access to these repositories, and \
         do not clone one that is here again. {SHARED}",
        folder.display(),
        list.join("\n")
    )
}

/// What both notes say about work in the checkouts.
const SHARED: &str = "The project's folder has no git of its own, so run git, `gh`, builds and tests from inside a \
    repository's folder, and write a file's path from the project's folder, starting with its repository's folder. The \
    person and other sessions of this project use the same checkouts: before you change one, check its branch and its \
    uncommitted changes, and make a branch for your change. Never switch a branch or stash away uncommitted changes \
    that are not yours: make a git worktree of that repository outside the project's folder instead.";

/// The note's text for repositories `repos`, each its folder in `folder` and its remote's `owner/name`.
fn render(name: &str, folder: &Path, repos: &[(String, Option<String>)]) -> Option<String> {
    if repos.is_empty() {
        return None;
    }
    let mut list: Vec<String> = repos
        .iter()
        .take(MOST)
        .map(|(dir, remote)| match remote {
            Some(remote) => format!("- `{dir}/`: {remote}"),
            None => format!("- `{dir}/`"),
        })
        .collect();
    if repos.len() > MOST {
        list.push(format!(
            "- and {} more: list the folder to see them",
            repos.len() - MOST
        ));
    }
    Some(format!(
        "This session works in the Nexus project \"{name}\". Its folder, `{}`, is not a git repository itself: it \
         holds the project's repositories, each a git checkout in a folder of its own:\n\n{}\n\n\
         These checkouts are on this computer, and they are the code the person means by \"the project\", \"the repo\" \
         or \"the code\". Read, search and change their files where they are. Do not clone them again, and do not ask \
         the person for access to them. When the person names a repository, a file or a feature without saying where, \
         look for it in these folders first. {SHARED}",
        folder.display(),
        list.join("\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-project-place-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    fn repo(dir: &Path, remote: Option<&str>) {
        let git = dir.join(".git");
        std::fs::create_dir_all(&git).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap_or_else(|e| panic!("{e}"));
        let config = match remote {
            Some(url) => format!("[remote \"origin\"]\n\turl = {url}\n"),
            None => String::new(),
        };
        std::fs::write(git.join("config"), config).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn names_the_project_and_each_repository_in_its_folder() {
        let folder = scratch();
        repo(&folder.join("web"), Some("git@github.com:Acme/Web.git"));
        repo(&folder.join("api"), Some("https://github.com/acme/api"));
        repo(&folder.join("notes"), None);
        std::fs::create_dir_all(folder.join("logs")).unwrap_or_else(|e| panic!("{e}"));
        let text = note("Acme", &folder, &[]).expect("a note");
        assert!(text.contains("\"Acme\""), "{text}");
        assert!(text.contains(&folder.display().to_string()), "{text}");
        let api = text.find("- `api/`: acme/api").expect("api is listed");
        let notes = text.find("- `notes/`\n").expect("notes is listed with no remote");
        let web = text.find("- `web/`: acme/web").expect("web is listed");
        assert!(api < notes && notes < web, "in name order: {text}");
        assert!(
            !text.contains("logs"),
            "a folder that is no repository is left out: {text}"
        );
        assert!(
            !text.contains(" main"),
            "no branch, which changes as the agent works: {text}"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_repository_or_a_folder_with_none_gets_no_note() {
        let folder = scratch();
        assert_eq!(note("Empty", &folder, &[]), None);
        repo(&folder, Some("https://github.com/acme/one"));
        repo(&folder.join("vendored"), Some("https://github.com/acme/two"));
        assert_eq!(note("One", &folder, &[]), None, "a repository's agent finds it itself");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_long_list_ends_with_how_many_more() {
        let repos: Vec<_> = (0..MOST + 3).map(|n| (format!("r{n:02}"), None)).collect();
        let text = render("Big", Path::new("/p"), &repos).expect("a note");
        assert_eq!(text.matches("\n- `r").count(), MOST, "{text}");
        assert!(text.contains("- and 3 more: list the folder to see them"), "{text}");
    }
}
