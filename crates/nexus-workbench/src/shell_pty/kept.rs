//! What the person's shells showed, kept while an update replaces the app's service. Each comes back with its old text
//! above a new shell, in the same folder. Nothing runs again.
//!
//! The text can hold a secret that a program printed:
//!
//! - **It is on the disk only during the update.** The service that stops writes it. The next one deletes it before
//!   anything else, also when it cannot be read, and never reads a file older than [`FRESH`].
//! - **It is the person's own.** The file has mode 0600 in a folder of mode 0700, in `~/.nexus`, which the agent sandbox
//!   closes. A shell goes only to the person and the organization of its session: the service asks when it keeps it and
//!   again when it opens it.
//! - **No log line has it.**

use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use super::pty::{Pty, Start};
use super::{Shells, old_text};
use crate::{Result, secret_files};

/// The folder in `~/.nexus`.
const FOLDER: &str = "shells";
const FILE: &str = "shells.json";
/// The file's form. A service reads only its own.
const VERSION: u32 = 1;
/// An update starts the next service within this time. An older file is from one that did not.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// The most shells kept, the last used ones.
const MOST: usize = 32;
/// The most bytes of text kept in all, beside [`super::Limits::buffer`] for each.
const TEXT: usize = 8 * 1024 * 1024;
/// The shells' line under the old text.
const LINE: &str = "Nexus restarted after an update. This is a new shell.";

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    shells: Vec<Kept>,
}

/// One shell as it was.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Kept {
    id: String,
    session: String,
    folder: PathBuf,
    pub title: String,
    cols: u16,
    rows: u16,
    pub created_at: i64,
    /// The cursor after its last byte. The new shell's output goes on from there, so an app that read so far gets only
    /// what is new.
    pub head: u64,
    /// Base64.
    text: String,
}

impl Kept {
    pub(super) fn old_text(&self) -> Vec<u8> {
        STANDARD.decode(&self.text).unwrap_or_default()
    }

    /// What the new shell shows under the old text.
    pub(super) fn line(&self) -> String {
        format!("{}\r\n\x1b[2m{LINE}\x1b[0m\r\n", old_text::MODES_OFF)
    }
}

/// The shells before an update that did not come back yet, and since when they wait.
#[derive(Default)]
pub(super) struct Waiting {
    shells: Vec<Kept>,
    since: Option<Instant>,
}

/// The folder where the service of data folder `data` keeps them. None: a link stands in the way, which could lead out
/// of `~/.nexus`, the folder that the sandbox closes.
pub(super) fn place(home: &Path, data: &Path) -> Option<PathBuf> {
    let nexus = home.join(".nexus");
    let shells = nexus.join(FOLDER);
    let place = secret_files::store_base(&shells, data);
    let linked = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    let is_linked = [&nexus, &shells, &place].into_iter().any(|path| linked(path));
    (!is_linked).then_some(place)
}

/// Deletes the folder: the file, and what a write that was cut off left. True: nothing is left there.
fn delete(place: &Path) -> bool {
    match std::fs::remove_dir_all(place) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            eprintln!("nexus-workbench: the text of the shells before this start stays: {error}");
            false
        }
        _ => true,
    }
}

/// Whether the file was written for the update that started this service.
fn is_fresh(file: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(file) else {
        return false;
    };
    let age = meta.modified().map(|at| match at.elapsed() {
        Ok(age) => age,
        // The clock went back.
        Err(ahead) => ahead.duration(),
    });
    meta.is_file() && age.is_ok_and(|age| age <= FRESH)
}

impl Shells {
    /// Keeps the open shells for the service after an update. `mine`: whether a session is of the person and the
    /// organization that are signed in. A shell that ended is not kept, nor one that runs a command of its own: a new
    /// shell would run it again. Call it as the service stops, off the async threads.
    pub fn keep(&self, home: &Path, data: &Path, mine: impl Fn(&str) -> bool) -> Result<()> {
        let mut open: Vec<(String, std::sync::Arc<Pty>)> = match self.open.lock() {
            Ok(open) => open.iter().map(|(id, pty)| (id.clone(), pty.clone())).collect(),
            Err(_) => return Ok(()),
        };
        open.retain(|(_, pty)| {
            let mine = pty.session.as_deref().is_some_and(&mine);
            mine && pty.command.is_none() && !pty.state().exited
        });
        open.sort_by_cached_key(|(_, pty)| std::cmp::Reverse(pty.state().used));
        let mut room = TEXT;
        let shells: Vec<Kept> = open
            .into_iter()
            .take(MOST)
            .filter_map(|(id, pty)| {
                let session = pty.session.clone()?;
                let state = pty.state();
                let text = old_text::plain(&state.output.last(room.min(self.limits.buffer)));
                room -= text.len();
                Some(Kept {
                    id,
                    session,
                    folder: pty.folder.clone(),
                    title: state.title.clone(),
                    cols: state.size.0,
                    rows: state.size.1,
                    created_at: pty.created_at,
                    head: state.output.end(),
                    text: STANDARD.encode(text),
                })
            })
            .collect();
        if shells.is_empty() {
            return Ok(());
        }
        let file = File {
            version: VERSION,
            shells,
        };
        let bytes = serde_json::to_vec(&file).map_err(|error| error.to_string())?;
        let place = place(home, data).ok_or("~/.nexus or a folder in it is a link.")?;
        if !delete(&place) {
            return Err("An older file is in the way.".into());
        }
        nexus_client::config::create_private_dir(&place).map_err(|error| error.to_string())?;
        nexus_client::config::write_private(&place.join(FILE), &bytes).map_err(|error| error.to_string())
    }

    /// Takes over the shells that the service before this one kept, and deletes the file whatever it holds. Each opens
    /// in [`Shells::come_back`].
    pub fn take_over(&self, home: &Path, data: &Path) {
        let Some(place) = place(home, data) else { return };
        let file = place.join(FILE);
        let bytes = is_fresh(&file).then(|| std::fs::read(&file));
        if !delete(&place) {
            return;
        }
        let Some(bytes) = bytes else { return };
        let read = bytes.ok().and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok());
        let Some(read) = read.filter(|file| file.version == VERSION) else {
            // Without the reason, which could quote the file.
            eprintln!("nexus-workbench: the shells before the update could not be read");
            return;
        };
        *self.waiting() = Waiting {
            shells: read.shells,
            since: Some(Instant::now()),
        };
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Opens the shells that `session` had before the update, each under its old id and with its old text above.
    /// `mine`: whether the session is of the person and the organization that are signed in. For another one they wait,
    /// at most as long as a shell that nobody uses. Call it off the async threads.
    pub fn come_back(&self, session: &str, mine: impl FnOnce() -> bool) {
        // Held until they are open: a list that is asked for meanwhile has them.
        let mut waiting = self.waiting();
        if !waiting.shells.iter().any(|kept| kept.session == session) || !mine() {
            return;
        }
        let (back, others): (Vec<Kept>, _) = std::mem::take(&mut waiting.shells)
            .into_iter()
            .partition(|kept| kept.session == session);
        waiting.shells = others;
        for kept in back {
            let started = (self.start)(Start {
                folder: &kept.folder,
                cols: kept.cols,
                rows: kept.rows,
                command: None,
                shell: &self.shell,
                path: (self.path)(),
                buffer: self.limits.buffer,
                session: Some(kept.session.clone()),
                kept: Some(&kept),
            });
            match started {
                Ok(pty) => {
                    if let Ok(mut open) = self.open.lock() {
                        open.insert(kept.id, pty);
                    }
                }
                Err(error) => eprintln!("nexus-workbench: a shell did not come back after the update: {error}"),
            }
        }
    }

    /// Whether [`Shells::come_back`] has something to do for `session`. It never waits.
    pub fn may_come_back(&self, session: &str) -> bool {
        match self.waiting.try_lock() {
            Ok(waiting) => waiting.shells.iter().any(|kept| kept.session == session),
            // They open now.
            Err(_) => true,
        }
    }

    /// The session was deleted.
    pub(super) fn forget_waiting_in(&self, session: &str) {
        self.waiting().shells.retain(|kept| kept.session != session);
    }

    /// Forgets the shells that nobody opened for [`super::Limits::orphan`].
    pub(super) fn forget_waiting(&self) {
        let mut waiting = self.waiting();
        if waiting.since.is_some_and(|since| since.elapsed() >= self.limits.orphan) {
            *waiting = Waiting::default();
        }
    }
}
