//! Every note on this computer, whatever its scope, for the person's own views (Desktop settings, CLI).
//! Agent tools keep to the scopes of their session (`tools.rs`).

use std::io;
use std::path::Path;

use uuid::Uuid;

use crate::{Entries, Entry, Scope, Source, Store, parse_entry, read_dir_if_present, remove, valid_text};

/// The file that says the person turned shared memory off. No file and no `enabled` file: never turned on.
const OFF_BY_CHOICE: &str = "off";

/// How a scope reads in the person's views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeLabel {
    /// "All projects", "owner/repo", or a short folder path.
    pub title: String,
    /// What the scope covers, when the title alone does not say it.
    pub detail: Option<&'static str>,
}

/// The label for `scope`: "All projects" for personal notes, `owner/repo` for a GitHub origin (other hosts keep
/// their name), and a short folder path for a repository with no origin.
pub fn scope_label(scope: &Scope) -> ScopeLabel {
    scope_label_in(scope, std::env::home_dir().as_deref())
}

pub(crate) fn scope_label_in(scope: &Scope, home: Option<&Path>) -> ScopeLabel {
    let key = match scope {
        Scope::Personal => {
            return ScopeLabel {
                title: "All projects".into(),
                detail: None,
            };
        }
        Scope::Repository(key) => key,
    };
    if let Some(remote) = key.strip_prefix("remote:") {
        let title = remote.strip_prefix("github.com/").unwrap_or(remote);
        return ScopeLabel {
            title: title.into(),
            detail: None,
        };
    }
    let path = key
        .strip_prefix("git:")
        .or_else(|| key.strip_prefix("file:"))
        .unwrap_or(key);
    let path = without_verbatim(path);
    let path = Path::new(&path);
    // A checkout's Git folder names the checkout: `/src/app/.git` is `/src/app`.
    let path = match path.parent() {
        Some(checkout) if path.file_name().is_some_and(|name| name == ".git") => checkout,
        _ => path,
    };
    let title = match home.and_then(|home| inside_home(path, home)) {
        Some(inside) => format!("~/{inside}"),
        None => path.display().to_string(),
    };
    ScopeLabel {
        title,
        detail: Some("This repository and its worktrees"),
    }
}

/// `\\?\C:\x` as `C:\x`, and `\\?\UNC\server\x` as `\\server\x`: Windows' long form of a path, as canonicalize
/// gives it, in its usual form.
fn without_verbatim(path: &str) -> String {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
    }
}

/// The rest of `path` inside `home`, if any. Windows compares folder names without case.
fn inside_home(path: &Path, home: &Path) -> Option<String> {
    let path = path.to_string_lossy();
    let home = without_verbatim(&home.to_string_lossy());
    let home = home.trim_end_matches(['\\', '/']);
    let head = path.get(..home.len())?;
    let same = if cfg!(windows) {
        head.eq_ignore_ascii_case(home)
    } else {
        head == home
    };
    // `/home/me2` is not inside `/home/me`: the rest starts at a folder separator.
    let rest = &path[home.len()..];
    if home.is_empty() || !same || !rest.starts_with(['\\', '/']) {
        return None;
    }
    let rest = rest.trim_start_matches(['\\', '/']);
    (!rest.is_empty()).then(|| rest.to_string())
}

/// Who saved a note, in the person's words: "You", "Agent", "Imported from Claude Code".
pub fn saved_by(source: &Source) -> String {
    match source {
        Source::Person => "You".into(),
        Source::Session { .. } => "Agent".into(),
        Source::Native { agent, .. } => format!("Imported from {}", agent_name(agent)),
    }
}

fn agent_name(agent: &str) -> &str {
    match agent {
        "claude" => "Claude Code",
        "codex" => "Codex",
        other => other,
    }
}

/// Whether the repository's checkout is gone from this computer. Only a repository with no origin can tell: its
/// notes follow its Git folder. A repository with an origin matches any clone, so it is never gone.
pub fn checkout_gone(scope: &Scope) -> bool {
    match scope {
        Scope::Repository(key) => key.strip_prefix("git:").is_some_and(|dir| !Path::new(dir).exists()),
        Scope::Personal => false,
    }
}

impl Store {
    /// Personal notes and the notes of every repository, oldest first.
    pub fn all_entries(&self) -> io::Result<Entries> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        self.read_all_entries()
    }

    pub(crate) fn read_all_entries(&self) -> io::Result<Entries> {
        let mut result = Entries::default();
        self.read_scope(&Scope::Personal, &mut result)?;
        if let Some(folders) = read_dir_if_present(&self.root.join("repositories"))? {
            for folder in folders {
                let folder = folder?;
                if folder.file_type()?.is_dir() {
                    self.read_repository_folder(&folder.path(), &mut result)?;
                }
            }
        }
        result
            .entries
            .sort_by_key(|entry| (entry.created_at, entry.created_at_nanos, entry.id));
        Ok(result)
    }

    /// A repository folder's notes. Each note names its repository; a note in another repository's folder is skipped.
    fn read_repository_folder(&self, dir: &Path, result: &mut Entries) -> io::Result<()> {
        let Some(files) = read_dir_if_present(dir)? else {
            return Ok(());
        };
        for file in files {
            let file = file?;
            if !crate::is_note_file(&file)? {
                continue;
            }
            let entry = parse_entry(&file.path())
                .ok()
                .filter(|entry| matches!(entry.scope, Scope::Repository(_)) && self.entry_dir(&entry.scope) == dir);
            match entry {
                Some(entry) => result.entries.push(entry),
                None => result.skipped += 1,
            }
        }
        Ok(())
    }

    fn find_anywhere(&self, id: Uuid) -> io::Result<Option<Entry>> {
        Ok(self
            .read_all_entries()?
            .entries
            .into_iter()
            .find(|entry| entry.id == id))
    }

    /// Replace a note's text wherever it is kept. For the person's own views; agents use [`Store::edit`].
    pub fn edit_by_id(&self, id: Uuid, text: &str) -> io::Result<bool> {
        let text = valid_text(text)?;
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let Some(mut entry) = self.find_anywhere(id)? else {
            return Ok(false);
        };
        entry.text = text.to_string();
        self.write_entry(&entry)?;
        Ok(true)
    }

    /// Delete a note wherever it is kept. For the person's own views; agents use [`Store::forget`].
    pub fn forget_by_id(&self, id: Uuid) -> io::Result<bool> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        match self.find_anywhere(id)? {
            Some(entry) => remove(&self.entry_dir(&entry.scope).join(format!("{id}.md"))),
            None => Ok(false),
        }
    }

    /// Delete every note of one scope.
    pub fn forget_scope(&self, scope: &Scope) -> io::Result<usize> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let mut forgotten = 0;
        for entry in self.read_all_entries()?.entries {
            if &entry.scope == scope && remove(&self.entry_dir(scope).join(format!("{}.md", entry.id)))? {
                forgotten += 1;
            }
        }
        Ok(forgotten)
    }

    /// Give every note of `from` to `to`: a repository found again in another folder. Returns how many moved.
    pub fn reconnect(&self, from: &Scope, to: &Scope) -> io::Result<usize> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let mut moved = 0;
        for mut entry in self.read_all_entries()?.entries {
            if &entry.scope != from || from == to {
                continue;
            }
            entry.scope = to.clone();
            // Write the new copy first, so a failure leaves the note where it was.
            self.write_entry(&entry)?;
            remove(&self.entry_dir(from).join(format!("{}.md", entry.id)))?;
            moved += 1;
        }
        Ok(moved)
    }

    /// Whether the person turned shared memory off, as opposed to never turning it on.
    pub fn off_by_choice(&self) -> io::Result<bool> {
        match std::fs::metadata(self.root.join(OFF_BY_CHOICE)) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn record_choice(&self, enabled: bool) -> io::Result<()> {
        let marker = self.root.join(OFF_BY_CHOICE);
        if enabled {
            remove(&marker).map(drop)
        } else {
            crate::write_atomic(&marker, b"")
        }
    }
}

/// What "Forget all" removes: notes in repositories, how many repositories, and personal notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub repository_notes: usize,
    pub repositories: usize,
    pub personal_notes: usize,
}

impl Counts {
    pub fn of(entries: &[Entry]) -> Self {
        let mut repositories = std::collections::BTreeSet::new();
        let mut counts = Counts::default();
        for entry in entries {
            match &entry.scope {
                Scope::Personal => counts.personal_notes += 1,
                Scope::Repository(key) => {
                    counts.repository_notes += 1;
                    repositories.insert(key);
                }
            }
        }
        counts.repositories = repositories.len();
        counts
    }

    /// "Forget 3 notes in 2 repositories and your 4 notes for all projects?"
    pub fn forget_question(&self) -> String {
        let plural = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        let repositories = format!(
            "{} in {}",
            plural(self.repository_notes, "note", "notes"),
            plural(self.repositories, "repository", "repositories")
        );
        let personal = format!("your {} for all projects", plural(self.personal_notes, "note", "notes"));
        match (self.repository_notes, self.personal_notes) {
            (0, 0) => "Forget all notes?".into(),
            (0, _) => format!("Forget {personal}?"),
            (_, 0) => format!("Forget {repositories}?"),
            _ => format!("Forget {repositories} and {personal}?"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_say_who_saved_a_note() {
        assert_eq!(saved_by(&Source::Person), "You");
        let session = Source::Session {
            agent: "codex".into(),
            session: "s".into(),
        };
        assert_eq!(saved_by(&session), "Agent");
        let imported = |agent: &str| Source::Native {
            agent: agent.into(),
            profile: String::new(),
            file: "MEMORY.md".into(),
        };
        assert_eq!(saved_by(&imported("claude")), "Imported from Claude Code");
        assert_eq!(saved_by(&imported("codex")), "Imported from Codex");
    }

    #[test]
    fn a_folder_repository_is_gone_when_its_git_folder_is() {
        let tmp = tempfile::tempdir().unwrap();
        let here = Scope::Repository(format!("git:{}", tmp.path().display()));
        assert!(!checkout_gone(&here));
        assert!(checkout_gone(&Scope::Repository("git:/no/such/folder/.git".into())));
        assert!(!checkout_gone(&Scope::Repository("remote:github.com/o/r".into())));
        assert!(!checkout_gone(&Scope::Personal));
    }

    #[test]
    fn reconnect_moves_a_repositorys_notes_to_another() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("memory"));
        store.set_enabled(true).unwrap();
        let old = Scope::Repository("git:/gone/.git".into());
        let new = Scope::Repository("git:/here/.git".into());
        let note = store.remember(old.clone(), Source::Person, "Keep me").unwrap();
        store.remember(Scope::Personal, Source::Person, "Stay").unwrap();
        assert_eq!(store.reconnect(&old, &new).unwrap(), 1);
        let entries = store.all_entries().unwrap().entries;
        let moved = entries.iter().find(|entry| entry.id == note.id).unwrap();
        assert_eq!(moved.scope, new);
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn labels_say_where_a_note_applies() {
        let home = Path::new("/home/me");
        let label = |key: &str| scope_label_in(&Scope::Repository(key.into()), Some(home));
        assert_eq!(scope_label_in(&Scope::Personal, Some(home)).title, "All projects");
        assert_eq!(
            label("remote:github.com/nexus-xyz/nexus-apps").title,
            "nexus-xyz/nexus-apps"
        );
        assert_eq!(
            label("remote:code.example:8443/team/app").title,
            "code.example:8443/team/app"
        );
        assert_eq!(label("remote:github.com/a/b").detail, None);
        let local = label("git:/home/me/src/app/.git");
        assert_eq!(local.title, "~/src/app");
        assert_eq!(local.detail, Some("This repository and its worktrees"));
        assert_eq!(label("git:/srv/bare.git").title, "/srv/bare.git");
        assert_eq!(label("file:/srv/origin").title, "/srv/origin");
        // A Windows path that Git or canonicalize gave in its long form reads in its usual one.
        assert_eq!(without_verbatim(r"\\?\C:\Users\me\src\app"), r"C:\Users\me\src\app");
        assert_eq!(without_verbatim(r"\\?\UNC\server\share\app"), r"\\server\share\app");
        assert_eq!(without_verbatim("/srv/app"), "/srv/app");
        assert_eq!(label("git:/home/me2/app/.git").title, "/home/me2/app");
        assert_eq!(label("git:/home/me/.git").title, "/home/me");
    }

    #[test]
    fn the_person_sees_and_changes_notes_in_every_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("memory"));
        store.set_enabled(true).unwrap();
        let a = Scope::Repository("remote:github.com/o/a".into());
        let b = Scope::Repository("remote:github.com/o/b".into());
        let personal = store.remember(Scope::Personal, Source::Person, "Mine").unwrap();
        let in_a = store.remember(a.clone(), Source::Person, "A").unwrap();
        store.remember(b.clone(), Source::Person, "B1").unwrap();
        store.remember(b.clone(), Source::Person, "B2").unwrap();
        // A note copied into another repository's folder by hand is not that repository's.
        std::fs::copy(
            store.entry_dir(&a).join(format!("{}.md", in_a.id)),
            store.entry_dir(&b).join(format!("{}.md", Uuid::new_v4())),
        )
        .unwrap();

        let all = store.all_entries().unwrap();
        assert_eq!(all.entries.len(), 4);
        assert_eq!(all.skipped, 1);
        let counts = Counts::of(&all.entries);
        assert_eq!(
            counts.forget_question(),
            "Forget 3 notes in 2 repositories and your 1 note for all projects?"
        );

        assert!(store.edit_by_id(in_a.id, "A, edited").unwrap());
        assert!(!store.edit_by_id(Uuid::new_v4(), "Nothing").unwrap());
        assert!(store.forget_by_id(personal.id).unwrap());
        assert!(!store.forget_by_id(personal.id).unwrap());
        assert_eq!(store.forget_scope(&b).unwrap(), 2);
        let left = store.all_entries().unwrap().entries;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text, "A, edited");
    }

    #[test]
    fn markdown_export_of_everything_names_each_notes_place() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("memory"));
        store.set_enabled(true).unwrap();
        store.remember(Scope::Personal, Source::Person, "Mine").unwrap();
        for repo in ["a", "b"] {
            let scope = Scope::Repository(format!("remote:github.com/o/{repo}"));
            store.remember(scope, Source::Person, &format!("In {repo}")).unwrap();
        }
        let file = tmp.path().join("export.md");
        assert_eq!(store.export_all_markdown(&file).unwrap(), 3);
        let text = std::fs::read_to_string(file).unwrap();
        for part in ["## All projects (", "Mine", "## o/a (", "In a", "## o/b (", "In b"] {
            assert!(text.contains(part), "{part} in {text}");
        }
    }

    #[test]
    fn forget_question_names_only_what_is_there() {
        let counts = |repository_notes, repositories, personal_notes| Counts {
            repository_notes,
            repositories,
            personal_notes,
        };
        assert_eq!(
            counts(0, 0, 2).forget_question(),
            "Forget your 2 notes for all projects?"
        );
        assert_eq!(counts(1, 1, 0).forget_question(), "Forget 1 note in 1 repository?");
        assert_eq!(counts(0, 0, 0).forget_question(), "Forget all notes?");
    }

    #[test]
    fn turning_off_is_recorded_and_turning_on_clears_it() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("memory"));
        assert!(!store.off_by_choice().unwrap());
        store.set_enabled(false).unwrap();
        assert!(!store.off_by_choice().unwrap(), "never on: nothing to record");
        store.set_enabled(true).unwrap();
        assert!(!store.off_by_choice().unwrap());
        store.set_enabled(false).unwrap();
        assert!(store.off_by_choice().unwrap());
        assert!(!store.enabled().unwrap());
        store.set_enabled(true).unwrap();
        assert!(!store.off_by_choice().unwrap());
        assert!(store.disable_if_empty().unwrap());
        assert!(store.off_by_choice().unwrap());
    }
}
