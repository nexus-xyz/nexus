use super::*;
use crate::clone::leftovers::tests::{NEW_TIMES, Project};

/// Puts an index with the entry `path` beside `project`'s clone, and answers the command that a script takes it with.
/// git adds no such entry, so a name of the same length is changed in the file.
fn index_with(project: &Project, path: &str) -> &'static str {
    let stands_in = format!("{}{}", "Q".repeat(path.len() - 2), "/x");
    project.sh(&format!(
        "mkdir -p '{0}'; printf '#!/bin/sh\\ntouch ran\\n' > '{stands_in}'; chmod 755 '{stands_in}'; git add '{stands_in}'",
        &stands_in[..stands_in.len() - 2]
    ));
    rename_entry(
        &project.web.join(".git/index"),
        &stands_in,
        path,
        &project.root.join("index"),
    );
    project.sh(&format!("git rm -rfq --cached '{stands_in}'; rm -r Q*"));
    "cp ../index .git/index"
}

/// Writes the index `from` to `to`, with the entry `old` named `new`, which is as long.
fn rename_entry(from: &Path, old: &str, new: &str, to: &Path) {
    let mut index = std::fs::read(from).expect("index");
    let at = index
        .windows(old.len())
        .position(|bytes| bytes == old.as_bytes())
        .expect("the entry");
    index[at..at + new.len()].copy_from_slice(new.as_bytes());
    let _ = std::fs::remove_file(to);
    std::fs::write(to, index).expect("index");
}

/// With and without settings that the host takes out.
#[test]
fn a_setup_that_leaves_an_index_with_a_path_git_refuses_fails() {
    for path in ["../planted", ".git/hooks/post-commit"] {
        for more in [
            "",
            "git config core.hooksPath .husky/_; echo '* filter=x' > .git/info/attributes",
        ] {
            let project = Project::new();
            let take = index_with(&project, path);
            assert!(!project.web.join(path).exists());
            let (ended, log) = project.setup(&format!("{take}\n{more}"));
            let why = ended.err().unwrap_or_default();
            assert!(why.contains("could not check or clean"), "{path} {more}: {why} {log}");
            assert!(!project.web.join(path).exists(), "{path} {more}: it was written");
        }
    }
}

/// The index of a worktree is checked too, and a name with unusual bytes, a merge and a new file are no reason to fail.
#[test]
fn usual_indexes_pass_and_a_worktrees_own_is_checked() {
    let project = Project::new();
    let path = std::env::var("PATH").unwrap_or_default();
    project.sh(
        "git branch side; echo a > f; printf x > \"$(printf 'l\\351.txt')\"; git add .; git commit --quiet -m a\n\
         git checkout --quiet side; echo b > f; git add .; git commit --quiet -m b; git merge --quiet main || true\n\
         echo new > new; git add -N new; git worktree add --quiet ../tree main",
    );
    assert!(project.sh("git ls-files --unmerged").contains("\tf\n"));
    assert!(has_only_paths_git_takes(&project.web, &path));
    project.sh("git merge --abort || git reset --quiet --hard");
    index_with(&project, "../planted");
    project.sh("cp .git/worktrees/tree/index ../own; cp ../index .git/worktrees/tree/index");
    assert!(!has_only_paths_git_takes(&project.web, &path));

    // An index in two parts: the second one is beside it, and the clone's own folder has another of that name.
    project.sh(
        "cp ../own .git/worktrees/tree/index; cd ../tree; mkdir QQ; echo x > QQ/planted; git add QQ\n\
         git update-index --split-index; cd ../web; cp .git/worktrees/tree/sharedindex.* .git/",
    );
    assert!(has_only_paths_git_takes(&project.web, &path));
    let name = project.sh("cd .git/worktrees/tree; ls sharedindex.*");
    let part = project.web.join(".git/worktrees/tree").join(name.trim());
    rename_entry(&part, "QQ/planted", "../planted", &part);
    assert!(!has_only_paths_git_takes(&project.web, &path));
}

const FILTER: &str = "git config filter.nb.clean 'touch ../cleaned; sed s/large/pointer/'\n\
                      git config filter.nb.smudge 'sed s/pointer/large/'";

/// The setup fails, the person edits a file, and Try again runs it once more. A tool can name its filter in a file that
/// is not in the repository.
#[test]
fn an_edit_from_before_the_setup_to_a_file_with_a_filter_stays() {
    for attributes in [".gitattributes", ".git/info/attributes"] {
        let project = Project::new();
        project.sh("echo pointer > 'a b.nb'; echo pointer > c.nb; git add .; git commit --quiet -m files");
        let script =
            format!("printf '*.nb filter=nb\\n' > {attributes}\n{FILTER}\nrm c.nb; git checkout -- c.nb; {NEW_TIMES}");
        let (ended, _) = project.setup(&format!("{script}\nexit 1"));
        assert!(ended.is_err());
        // The person's own filter is there: the host does not run it.
        project.sh(&format!("{FILTER}\necho mine > 'a b.nb'; rm -f ../cleaned"));
        let path = std::env::var("PATH").unwrap_or_default();
        let differ = differing_without_filters(&project.web, &path).expect("git says");
        assert_eq!(differ.iter().map(String::as_str).collect::<Vec<_>>(), ["a b.nb"]);
        assert!(!project.root.join("cleaned").exists(), "a filter ran");

        let (ended, log) = project.setup(&script);
        assert_eq!(ended, Ok(()), "{log}");
        assert_eq!(
            project.sh("cat 'a b.nb' c.nb"),
            "mine\npointer\n",
            "{attributes}: {log}"
        );
        assert!(log.contains("changed before the setup stay as they are"), "{log}");
    }
}

#[test]
fn a_sparse_checkout_stays_sparse_when_files_are_put_back() {
    let project = Project::new();
    project.sh(
        "printf '*.nb filter=nb\\n' > .gitattributes; mkdir in out; echo pointer > in/a.nb; echo pointer > out/b.nb\n\
         git add .; git commit --quiet -m files; git sparse-checkout set --cone in",
    );
    let (ended, log) = project.setup(&format!(
        "{FILTER}\nrm in/a.nb; git checkout -- in/a.nb; cat in/a.nb; touch -t 200101010000 in/a.nb"
    ));
    assert_eq!(ended, Ok(()), "{log}");
    assert!(log.contains("\nlarge\n"), "the filter did not run: {log}");
    assert_eq!(project.sh("cat in/a.nb; git ls-files -t out"), "pointer\nS out/b.nb\n");
    assert!(!project.web.join("out").exists());
    assert_eq!(project.sh("git status --short -uno"), "");
}

/// A setup that ended with a clone that is not clean is tried again in the clone, not in a copy beside it.
#[cfg(target_os = "linux")]
#[test]
fn only_clean_clones_are_copied_for_a_setup() {
    let path = std::env::var("PATH").unwrap_or_default();
    let (clean, unclean) = (Project::new(), Project::new());
    let take = index_with(&unclean, "../planted");
    assert!(unclean.setup(take).0.is_err());
    // An earlier run held it, and it is clean.
    crate::clone::hold_history(&[&clean.web]);
    clean.sh("git config core.hooksPath .husky/_");

    assert!(!crate::clone::all_clean(
        &[&clean.web, &unclean.web],
        &path,
        &mut Vec::new()
    ));
    assert!(!crate::clone::cleared(&clean.web) && !crate::clone::cleared(&unclean.web));
    clean.sh("git config url.https://me:key@example.com/.insteadOf x; git config alias.own status");
    let mut taken_out = Vec::new();
    assert!(crate::clone::all_clean(&[&clean.web], &path, &mut taken_out));
    let told = crate::clone::leftovers::taken_out_before(&taken_out);
    assert!(told.contains("url.*.insteadof") && told.contains("alias.own"), "{told}");
    assert!(!told.contains("key@"), "{told}");
    assert!(crate::clone::cleared(&clean.web));
    assert_eq!(clean.sh("git config --get core.hooksPath || true"), "");
}
