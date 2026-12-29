use std::path::PathBuf;

use super::*;
use crate::git;

/// A project's folder, as a test makes it.
struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Folder {
        Folder(tempfile::tempdir().expect("a folder"))
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn write(&self, path: &str) {
        let file = self.at(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        std::fs::write(file, "x\n").expect("a file");
    }

    /// A clone of GitHub's `source` at `folder` ("" is the project's folder), with `files` committed.
    fn clone_of(&self, folder: &str, source: &str, files: &[&str]) {
        let dir = self.at(folder);
        std::fs::create_dir_all(&dir).expect("a folder");
        let run = |args: &[&str]| git::git(&dir, args).unwrap_or_else(|error| panic!("git {args:?}: {error}"));
        run(&["init", "--quiet", "--initial-branch=main"]);
        for (name, value) in [
            ("user.name", "T"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            run(&["config", name, value]);
        }
        run(&["remote", "add", "origin", &format!("https://github.com/{source}.git")]);
        for file in files {
            std::fs::create_dir_all(dir.join(file).parent().expect("a folder")).expect("folders");
            std::fs::write(dir.join(file), "x\n").expect("a file");
        }
        run(&["add", "--all"]);
        run(&["commit", "--quiet", "--allow-empty", "-m", "Start"]);
    }

    fn search(&self, query: &str, repositories: &[&str]) -> Vec<ProjectFileMatch> {
        let args = SearchProjectFilesArgs {
            project: "p".into(),
            query: query.into(),
            by: SearchBy::Name,
            repositories: repositories.iter().map(|name| name.to_string()).collect(),
            cursor: None,
            limit: None,
        };
        search(self.0.path(), &args, 100).expect("a search").matches
    }
}

/// Each match as `path -> cloudPath`, with `?` for an untracked file.
fn shown(matches: &[ProjectFileMatch]) -> Vec<String> {
    let mark = |file: &ProjectFileMatch| if file.tracked { "" } else { "?" };
    matches
        .iter()
        .map(|file| {
            format!(
                "{}{} -> {}",
                file.path,
                mark(file),
                file.cloud_path.as_deref().unwrap_or("-")
            )
        })
        .collect()
}

#[test]
fn each_repository_of_a_project_is_its_own_folder_on_a_cloud_machine() {
    let folder = Folder::new();
    folder.clone_of("web", "acme/web", &["src/app.ts"]);
    // The person's own name for the clone: the cloud machine's is the repository's.
    folder.clone_of("backend", "acme/api", &["src/main.rs"]);
    folder.write("web/src/draft.ts");
    // Not a clone of the project's repositories.
    folder.write("logs/src.log");
    folder.write("notes-src.md");
    assert_eq!(
        shown(&folder.search("src", &["acme/web", "acme/api"])),
        [
            "backend/src/main.rs -> api/src/main.rs",
            "web/src/app.ts -> web/src/app.ts",
            "web/src/draft.ts? -> web/src/draft.ts",
        ]
    );
}

#[test]
fn a_single_repository_keeps_its_folder_on_a_cloud_machine() {
    let folder = Folder::new();
    folder.clone_of("web", "acme/web", &["README.md"]);
    assert_eq!(
        shown(&folder.search("readme", &["acme/web"])),
        ["web/README.md -> web/README.md"]
    );
    // A folder that is the clone itself: here its files are at the top.
    let itself = Folder::new();
    itself.clone_of("", "acme/web", &["README.md"]);
    assert_eq!(
        shown(&itself.search("readme", &["acme/web"])),
        ["README.md -> web/README.md"]
    );
}

#[test]
fn two_repositories_with_one_name_have_their_owners_in_front() {
    let folder = Folder::new();
    folder.clone_of("acme-web", "acme/web", &["a.txt"]);
    folder.clone_of("other-Web", "other/Web", &["b.txt"]);
    assert_eq!(
        shown(&folder.search(".txt", &["acme/web", "other/Web"])),
        ["acme-web/a.txt -> acme-web/a.txt", "other-Web/b.txt -> other-Web/b.txt"]
    );
}

#[test]
fn a_name_matches_where_either_session_finds_the_file() {
    let folder = Folder::new();
    folder.clone_of("backend", "acme/api", &["main.rs"]);
    assert_eq!(
        shown(&folder.search("api/", &["acme/api"])),
        ["backend/main.rs -> api/main.rs"]
    );
    assert_eq!(
        shown(&folder.search("backend/", &["acme/api"])),
        ["backend/main.rs -> api/main.rs"]
    );
}

#[test]
fn without_repositories_the_whole_folder_counts() {
    let folder = Folder::new();
    folder.clone_of("", "acme/web", &["a.txt"]);
    folder.write("b.txt");
    assert_eq!(shown(&folder.search(".txt", &[])), ["a.txt -> -", "b.txt? -> -"]);
}

#[test]
fn a_search_by_text_is_refused() {
    let folder = Folder::new();
    let args = SearchProjectFilesArgs {
        project: "p".into(),
        query: "x".into(),
        by: SearchBy::Text,
        repositories: Vec::new(),
        cursor: None,
        limit: None,
    };
    let refused = search(folder.0.path(), &args, 10).expect_err("refused");
    assert_eq!(refused.param, Some("by"));
}
