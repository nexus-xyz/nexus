//! Which files a commit from Changes takes: those of the view. The folder can have other changed files, such as the
//! person's own edits beside the agent's. These stay out until the person includes them, and the footer says so. The
//! pull request form does the same with the session's files ([`Outgoing`]), for these leave the computer.

use gpui_kit::SharedString;
use gpui_kit::component::diff::DiffFile;
use nexus_workbench::changes_source::ChangesSource;
use nexus_workbench::git::Stat;

use super::Place;

/// The uncommitted files, as the view splits them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pick {
    /// The view's own.
    files: Vec<String>,
    stat: Stat,
    /// The others that changed in the folder.
    others: Vec<String>,
    /// The person included the others.
    pub all: bool,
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
                pick.others.push(file.path().to_string());
            }
        }
        (!pick.others.is_empty()).then_some(pick)
    }

    /// The files that a commit names. None: every change.
    pub fn files(&self) -> Option<Vec<String>> {
        (!self.all).then(|| self.files.clone())
    }

    /// What a commit takes. None: every change.
    pub(super) fn stat(&self) -> Option<&Stat> {
        (!self.all).then_some(&self.stat)
    }

    /// The footer's line about the other files, and its button.
    pub fn line(&self) -> (String, &'static str) {
        let one = self.others.len() == 1;
        let files = if one { "file" } else { "files" };
        let (does, button) = match (self.all, one) {
            (false, true) => ("stays out", "Include it"),
            (false, false) => ("stay out", "Include them"),
            (true, true) => ("goes in too", "Leave it out"),
            (true, false) => ("go in too", "Leave them out"),
        };
        (format!("{} other changed {files} {does}", self.others.len()), button)
    }
}

/// What a pull request takes with it of the files that are not committed yet.
#[derive(Debug, Clone, PartialEq)]
pub enum Outgoing {
    /// All of them are the session's, or there are none.
    Own,
    /// There are others too.
    Mixed(Pick),
    /// Nobody can tell the session's from the others, so every one goes. The words say why.
    Unknown(&'static str),
}

const TOO_LARGE: &str = "the changes are too large to compare";
const UNREAD: &str = "Nexus could not read the changes";

impl Outgoing {
    /// Session `thread`'s, whose folder is at `place`.
    pub async fn read(place: &Place, thread: &str) -> Outgoing {
        let read = async |source: ChangesSource| match place {
            Place::Here(Err(error)) => Err(error.clone()),
            Place::Here(Ok(folder)) => folder.diff(Some(thread), &source).await,
            Place::Server(server) => server.diff(&source).await,
        };
        let (own, uncommitted) = futures::join!(read(ChangesSource::Session), read(ChangesSource::Uncommitted));
        Outgoing::of(own, uncommitted)
    }

    /// From the session's patch and the uncommitted one, each with whether it was cut.
    fn of(own: Result<(String, bool), String>, uncommitted: Result<(String, bool), String>) -> Outgoing {
        let files = |read: Result<(String, bool), String>| match read {
            Ok((_, true)) => Err(TOO_LARGE),
            Ok((patch, false)) => DiffFile::parse(&patch).map_err(|_| UNREAD),
            Err(_) => Err(UNREAD),
        };
        match (files(own), files(uncommitted)) {
            (_, Ok(uncommitted)) if uncommitted.is_empty() => Outgoing::Own,
            (Ok(own), Ok(uncommitted)) => Pick::new(&own, &uncommitted).map_or(Outgoing::Own, Outgoing::Mixed),
            (_, Err(why)) | (Err(why), _) => Outgoing::Unknown(why),
        }
    }

    /// The files that a commit names before the push. None: every change. `picks`: the session's computer can commit
    /// only some.
    pub fn files(&self, picks: bool) -> Option<Vec<String>> {
        match self {
            Outgoing::Mixed(pick) if picks => pick.files(),
            _ => None,
        }
    }

    /// What the form says before anything goes out, and its button when there is a choice.
    pub fn line(&self, picks: bool) -> Option<(String, Option<&'static str>)> {
        match self {
            Outgoing::Own => None,
            Outgoing::Mixed(pick) if picks => {
                let (line, button) = pick.line();
                Some((line, Some(button)))
            }
            Outgoing::Mixed(pick) => {
                let (files, go) = match pick.others.len() {
                    1 => ("file", "goes"),
                    _ => ("files", "go"),
                };
                let line = format!(
                    "{} changed {files} outside this session {go} in too. To leave out files, update Nexus on the \
                     session's computer.",
                    pick.others.len()
                );
                Some((line, None))
            }
            Outgoing::Unknown(why) => {
                let line =
                    format!("Every changed file in the folder goes in, also any that are not this session's: {why}.");
                Some((line, None))
            }
        }
    }

    /// The press: the others go in, or stay out again.
    pub fn toggle(&mut self) {
        if let Outgoing::Mixed(pick) = self {
            pick.all = !pick.all;
        }
    }

    /// `newer`, with the person's choice of this one.
    pub fn then(&self, newer: Outgoing) -> Outgoing {
        match (self, newer) {
            (Outgoing::Mixed(old), Outgoing::Mixed(new)) => Outgoing::Mixed(Pick { all: old.all, ..new }),
            (_, newer) => newer,
        }
    }

    /// Whether a push of `newer` publishes a file outside the session that this one did not say goes in.
    pub fn is_silent_about(&self, newer: &Outgoing, picks: bool) -> bool {
        match (self, newer) {
            (Outgoing::Unknown(_), _) | (_, Outgoing::Own) => false,
            (_, Outgoing::Unknown(_)) => true,
            (_, Outgoing::Mixed(new)) if picks && !new.all => false,
            (Outgoing::Mixed(old), Outgoing::Mixed(new)) => new.others.iter().any(|file| !old.others.contains(file)),
            (Outgoing::Own, Outgoing::Mixed(_)) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_says_what_goes_out_before_it_does() {
        let whole = |patch: &str| Ok((patch.to_owned(), false));
        let (agent, mine) = (edit("agent.rs"), edit("mine.rs"));
        let both = [agent.clone(), mine.clone()].concat();

        let mut out = Outgoing::of(whole(&agent), whole(&both));
        assert_eq!(out.files(true), Some(vec!["agent.rs".to_owned()]));
        let line = out.line(true).expect("a line");
        assert_eq!(line, ("1 other changed file stays out".into(), Some("Include it")));
        // An older computer would take the other file without a word.
        assert_eq!(out.files(false), None);
        let (line, button) = out.line(false).expect("a line");
        assert!(
            line.starts_with("1 changed file outside this session goes in too."),
            "{line}"
        );
        assert_eq!(button, None);
        out.toggle();
        assert_eq!(out.files(true), None);
        assert_eq!(
            out.then(Outgoing::of(whole(&agent), whole(&both))),
            out,
            "the choice stays"
        );

        // A file that changed after the form said what goes in is not published without a word.
        let more = Outgoing::of(whole(&agent), whole(&[both.clone(), edit("notes.md")].concat()));
        assert!(out.is_silent_about(&out.then(more.clone()), true), "all go in");
        let mut stays = out.clone();
        stays.toggle();
        assert!(
            !stays.is_silent_about(&stays.then(more.clone()), true),
            "it stays out too"
        );
        assert!(
            stays.is_silent_about(&stays.then(more.clone()), false),
            "an older computer takes it"
        );
        assert!(Outgoing::Own.is_silent_about(&more, false));
        assert!(Outgoing::Own.is_silent_about(&Outgoing::Unknown(TOO_LARGE), true));
        // The commit went through and the push did not: the next try goes on by itself.
        let committed = Outgoing::of(whole(&agent), whole(&mine));
        assert!(!out.is_silent_about(&out.then(committed), true));

        // All is committed already: the pull request goes out with that, and with no new commit.
        let out = Outgoing::of(whole(&agent), whole(&mine));
        assert_eq!(out.files(true), Some(vec![]));

        assert_eq!(Outgoing::of(whole(&both), whole(&agent)), Outgoing::Own);
        assert_eq!(Outgoing::of(Ok((both.clone(), true)), whole("")), Outgoing::Own);
        for (out, why) in [
            (Outgoing::of(Ok((agent.clone(), true)), whole(&both)), "too large"),
            (Outgoing::of(whole(&agent), Ok((both.clone(), true))), "too large"),
            (Outgoing::of(Err("no".into()), whole(&both)), "could not read"),
        ] {
            let (line, button) = out.line(true).expect("a line");
            assert!(line.starts_with("Every changed file") && line.contains(why), "{line}");
            assert_eq!((out.files(true), button), (None, None));
        }
    }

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
