//! Who wrote `.agents/resume`. It runs as the host's user with the person's credentials, so it runs only when the
//! repository, the person or an agent wrote it, never as a setup script left it.
//!
//! The host notes the file before each setup ([`before_setup`]) and compares it after ([`after_setup`]). A version that
//! the setup made or changed stays on the disk and is held ([`held`]). Any later change to the file ends that: only
//! the person and their agents work in the clone then.
//!
//! The note is in the host's private folder, which the setup's own OS user cannot enter. A setup that was cut off
//! leaves its note, so the next run still compares with the file from before the first one.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::AGENTS_RESUME;

/// Under the home folder.
const NOTE: &str = ".nexus/setup-resume.json";

/// The most a resume script may hold to be compared. A longer one counts as the setup's.
const MOST: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Script {
    /// The file itself, past any link.
    path: PathBuf,
    /// Unset: too long to compare, or not to be read.
    sha256: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Note {
    repo: PathBuf,
    /// The script as it was before the setup.
    before: Option<Script>,
    /// A setup has started and not ended.
    running: bool,
    /// The setup's version, which does not run.
    held: Option<Script>,
}

/// The script in `repo` now. Only a plain file counts: nothing else can run.
fn script(repo: &Path) -> Option<Script> {
    let path = repo.join(AGENTS_RESUME).canonicalize().ok()?;
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(&path).and_then(|file| file.take(MOST + 1).read_to_end(&mut bytes));
    let whole = read.is_ok() && bytes.len() as u64 <= MOST;
    let sha256 = whole.then(|| {
        Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    });
    Some(Script { path, sha256 })
}

/// The note about `repo`. An error when there is one that cannot be read.
fn note(home: &Path, repo: &Path) -> std::io::Result<Option<Note>> {
    let text = match std::fs::read(home.join(NOTE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let note: Note = serde_json::from_slice(&text).map_err(std::io::Error::other)?;
    Ok((note.repo == repo).then_some(note))
}

fn save(home: &Path, note: &Note) -> std::io::Result<()> {
    let file = home.join(NOTE);
    if let Some(folder) = file.parent() {
        crate::private_fs::create_dir_all(folder)?;
    }
    crate::private_fs::write(&file, &serde_json::to_vec(note).map_err(std::io::Error::other)?)
}

/// Notes the script of `repo` before its setup starts. On an error the setup must not start.
pub(super) fn before_setup(home: &Path, repo: &Path) -> std::io::Result<()> {
    let now = script(repo);
    let before = match note(home, repo)? {
        // What an earlier setup left is not the repository's.
        Some(old) if old.running || (old.held.is_some() && old.held == now) => old.before,
        _ => now,
    };
    save(
        home,
        &Note {
            repo: repo.to_path_buf(),
            before,
            running: true,
            held: None,
        },
    )
}

/// Compares the script of `repo` after its setup, once none of the setup's processes is left. Answers whether the
/// setup made or changed it.
pub(super) fn after_setup(home: &Path, repo: &Path) -> std::io::Result<bool> {
    let Some(mut note) = note(home, repo)? else {
        return Ok(false);
    };
    note.held = script(repo).filter(|now| now.sha256.is_none() || Some(now) != note.before.as_ref());
    note.running = false;
    save(home, &note)?;
    Ok(note.held.is_some())
}

/// Compares it after a run that was cut off and is not run again: the person's or an agent's next change counts.
pub(super) fn cut_off(home: &Path, repo: &Path) -> std::io::Result<()> {
    if note(home, repo)?.is_some_and(|note| note.running) {
        after_setup(home, repo)?;
    }
    Ok(())
}

/// Why the script of `repo` may not run, when it may not. A note that cannot be read holds it too.
pub(super) fn held(home: &Path, repo: &Path) -> Option<String> {
    let held = match note(home, repo) {
        Ok(None) => false,
        Ok(Some(note)) => note.running || (note.held.is_some() && note.held == script(repo)),
        Err(error) => {
            eprintln!("nexus-workbench: could not read ~/{NOTE}: {error}");
            true
        }
    };
    held.then(|| {
        format!(
            "{AGENTS_RESUME} did not run, because the setup script made or changed it. Commit it to the repository, \
             so that new machines run it, or edit it here"
        )
    })
}

#[cfg(all(test, unix))]
#[path = "resume_author_tests.rs"]
mod tests;
