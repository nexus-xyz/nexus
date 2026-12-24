//! Which files a commit from Changes takes: those of the view. The folder can have other changed files, such as the
//! person's own edits beside the agent's. These stay out until the person includes them, and the footer says so.

use gpui_kit::SharedString;
use gpui_kit::component::diff::DiffFile;
use nexus_workbench::changes_source::ChangesSource;
use nexus_workbench::git::Stat;

/// The uncommitted files, as the view splits them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Pick {
    /// The view's own.
    files: Vec<String>,
    stat: Stat,
    /// How many others changed in the folder.
    others: usize,
    /// The person included the others.
    pub(super) all: bool,
}

/// Whether `source` can leave out some uncommitted files. A commit's view shows none of them, so a commit from there
/// takes every change, as one from the view of the uncommitted files does.
pub(super) fn can_leave_out(source: &ChangesSource) -> bool {
    match source {
        ChangesSource::Session | ChangesSource::Turn(_) | ChangesSource::Branch => true,
        ChangesSource::Uncommitted | ChangesSource::Commit(_) => false,
    }
}

fn paths(file: &DiffFile) -> impl Iterator<Item = &SharedString> {
    [file.original_path(), file.modified_path(), Some(file.path())]
        .into_iter()
        .flatten()
}

impl Pick {
    /// What the view with `shown` takes of the `uncommitted` files. None: all of them, so a commit needs no list.
    pub(super) fn new(shown: &[DiffFile], uncommitted: &[DiffFile]) -> Option<Pick> {
        let shown: std::collections::HashSet<&SharedString> = shown.iter().flat_map(paths).collect();
        let mut pick = Pick::default();
        for file in uncommitted {
            if paths(file).any(|path| shown.contains(path)) {
                pick.files.push(file.path().to_string());
                pick.stat.files += 1;
                pick.stat.insertions += file.additions() as u32;
                pick.stat.deletions += file.deletions() as u32;
            } else {
                pick.others += 1;
            }
        }
        (pick.others > 0).then_some(pick)
    }

    /// The files that a commit names. None: every change.
    pub(super) fn files(&self) -> Option<Vec<String>> {
        (!self.all).then(|| self.files.clone())
    }

    /// What a commit takes. None: every change.
    pub(super) fn stat(&self) -> Option<&Stat> {
        (!self.all).then_some(&self.stat)
    }

    /// The footer's line about the other files, and its button.
    pub(super) fn line(&self) -> (String, &'static str) {
        let one = self.others == 1;
        let files = if one { "file" } else { "files" };
        let (does, button) = match (self.all, one) {
            (false, true) => ("stays out", "Include it"),
            (false, false) => ("stay out", "Include them"),
            (true, true) => ("goes in too", "Leave it out"),
            (true, false) => ("go in too", "Leave them out"),
        };
        (format!("{} other changed {files} {does}", self.others), button)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(patch: &str) -> Vec<DiffFile> {
        DiffFile::parse(patch).unwrap_or_else(|error| panic!("{error}"))
    }

    fn edit(path: &str) -> String {
        format!(
            "diff --git a/{path} b/{path}\nindex 1111111..2222222 100644\n--- a/{path}\n+++ b/{path}\n\
             @@ -1,1 +1,2 @@\n-old\n+new\n+more\n"
        )
    }

    const RENAME: &str = "diff --git a/old.rs b/new.rs\nsimilarity index 100%\nrename from old.rs\nrename to new.rs\n";

    #[test]
    fn a_commit_takes_the_files_of_the_view_and_counts_the_others() {
        // The view's `done.rs` is committed already.
        let shown = read(&[edit("agent.rs"), edit("done.rs")].concat());
        let uncommitted = read(&[edit("agent.rs"), edit("mine.rs"), edit("notes.md")].concat());
        let mut pick = Pick::new(&shown, &uncommitted).expect("two others");
        assert_eq!(pick.files(), Some(vec!["agent.rs".to_owned()]));
        let stat = pick.stat().expect("only some");
        assert_eq!((stat.files, stat.insertions, stat.deletions), (1, 2, 1));
        assert_eq!(pick.line(), ("2 other changed files stay out".into(), "Include them"));
        pick.all = true;
        assert_eq!((pick.files(), pick.stat()), (None, None), "every change");
        assert_eq!(
            pick.line(),
            ("2 other changed files go in too".into(), "Leave them out")
        );
    }

    #[test]
    fn a_view_with_every_change_needs_no_list() {
        let all = read(&[edit("a.rs"), edit("b.rs")].concat());
        assert_eq!(Pick::new(&all, &all), None);
        assert_eq!(Pick::new(&all, &all[..1]), None);
        assert_eq!(Pick::new(&all, &[]), None);
    }

    #[test]
    fn a_view_with_no_uncommitted_file_takes_none() {
        let pick = Pick::new(&read(&edit("done.rs")), &read(&edit("mine.rs"))).expect("one other");
        assert_eq!(pick.files(), Some(Vec::new()));
        assert_eq!(pick.line(), ("1 other changed file stays out".into(), "Include it"));
    }

    #[test]
    fn a_renamed_file_is_known_by_its_old_and_its_new_name() {
        let gone = "diff --git a/old.rs b/old.rs\ndeleted file mode 100644\nindex 1111111..0000000\n--- a/old.rs\n\
                    +++ /dev/null\n@@ -1,1 +0,0 @@\n-old\n";
        let theirs = edit("mine.rs");
        let pick = Pick::new(&read(gone), &read(&[RENAME, &theirs].concat())).expect("one other");
        assert_eq!(pick.files(), Some(vec!["new.rs".to_owned()]));
        let pick = Pick::new(&read(RENAME), &read(&[gone, &theirs].concat())).expect("one other");
        assert_eq!(pick.files(), Some(vec!["old.rs".to_owned()]));
    }
}
