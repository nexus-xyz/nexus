//! Which new files the session's agent made, so that putting the files back removes those and no other.
//!
//! A checkpoint says what the folder held when a turn ended, never who wrote it. The session's log does: every agent's
//! new file is a `Write` call. A file that a command made, one that the person made, and one that changed after the
//! agent's last turn with it all stay, for nothing shows that the agent made what is there now. Only plain files go: a
//! link, and a repository inside the folder with all that is in it, stay whoever made them.
//!
//! What goes or is written over is in a copy that the session keeps with its checkpoints. A file that the copy cannot
//! hold stays as it is.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use crate::changes_source::{FILE_TOOLS, checkpoint_prefix, turn_refs};
use crate::event::{StoredEvent, WbEvent};
use crate::git::{self, RevertStep};
use crate::{Result, Workbench, now_ms};

/// What putting the files back did, or would do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WentBack {
    /// How many files changed.
    pub files: u32,
    /// The files that came since the turn and are still there: nothing shows that the agent made them as they are.
    pub stayed: Vec<String>,
}

/// What there is to know before the folder is read.
pub(crate) struct PlanBack {
    pub dir: PathBuf,
    pub target: String,
    /// The prefix of the session's checkpoints.
    pub checkpoints: String,
    /// The name that the copy of the files gets.
    pub copy: String,
    pub made: HashMap<String, Made>,
    /// The checkpoint that a restore brought the files back from, when this takes the restore back. A new file that is
    /// still as it is there goes too.
    pub put: Option<String>,
}

/// What putting the files back would do.
pub(crate) struct Going {
    /// The snapshot of the files as they are now.
    pub now: String,
    pub steps: Vec<RevertStep>,
    pub stayed: Vec<String>,
    /// Files in the way of an older one that the snapshot does not have. They stay.
    pub unseen: Vec<String>,
}

impl PlanBack {
    /// Takes back a restore in `dir` that brought the files back from the checkpoint `put`. `target`: the copy that it
    /// kept.
    pub(crate) fn undo(thread_id: &str, dir: PathBuf, target: String, put: String, events: &[StoredEvent]) -> PlanBack {
        PlanBack {
            dir,
            target,
            checkpoints: checkpoint_prefix(thread_id),
            copy: copy_name(thread_id, events),
            made: HashMap::new(),
            put: Some(put),
        }
    }

    /// Puts the files back. Not `now`: only says what that would do.
    pub(crate) async fn take(self, now: bool) -> Result<WentBack> {
        let taken = nexus_task::spawn_blocking(move || {
            let Going {
                now: copy,
                steps,
                stayed,
                unseen,
            } = self.read()?;
            if now && !steps.is_empty() {
                // What the copy lacks is not new after the restore, so taking the restore back never deletes it.
                let copy = git::note_left_out(&self.dir, copy, unseen)?;
                git::set_ref(&self.dir, &self.copy, &copy)
                    .map_err(|error| format!("Nothing changed, because no copy of the files could be kept: {error}"))?;
                git::take_steps(&self.dir, &self.target, &steps)?;
            }
            let files = u32::try_from(steps.len()).unwrap_or(u32::MAX);
            Ok(WentBack { files, stayed })
        });
        taken.await.map_err(|error| error.to_string())?
    }

    /// What changes, and which files stay. An error when one of those is where an older file must come back.
    pub(crate) fn read(&self) -> Result<Going> {
        let now = git::snapshot(&self.dir)?;
        let mut steps = git::revert_steps(&self.dir, &now, &self.target)?;
        let names = git::refs(&self.dir, &self.checkpoints)?;
        let unseen = steps.iter().filter(|step| step.kept && step.is_missing());
        let unseen = unseen.filter(|step| a_file_at(&self.dir.join(&step.path)));
        let unseen = unseen.map(|step| step.path.clone()).collect();
        let put = match &self.put {
            Some(put) => {
                let new: Vec<&str> = steps
                    .iter()
                    .filter(|step| !step.kept)
                    .map(|step| step.path.as_str())
                    .collect();
                git::entries(&self.dir, put, &new)?
            }
            None => HashMap::new(),
        };
        let stayed = keep_others(&self.dir, &names, &mut steps, &self.made, &put)?;
        match in_the_way(&self.dir, &steps) {
            None => Ok(Going {
                now,
                steps,
                stayed,
                unseen,
            }),
            Some((blocks, path)) => Err(format!(
                "{} is where {path} must come back, and nothing shows that the agent made it. Nothing changed. Move it, \
                 then try again.",
                blocks.display()
            )),
        }
    }
}

impl Workbench {
    pub(crate) fn plan_back(&self, thread_id: &str, turn: i64) -> Result<PlanBack> {
        let (dir, target) = self.revert_target(thread_id, turn)?;
        let events = self.reader().events_after(thread_id, 0)?;
        let made = made(&events, turn, &dir);
        Ok(PlanBack {
            dir,
            target,
            checkpoints: checkpoint_prefix(thread_id),
            copy: copy_name(thread_id, &events),
            made,
            put: None,
        })
    }
}

/// Named apart from turn ends (a letter after the number), and from the copy of a try that failed.
fn copy_name(thread_id: &str, events: &[StoredEvent]) -> String {
    let last = events.last().map_or(0, |event| event.seq);
    format!("{}{last:010}k{}", checkpoint_prefix(thread_id), now_ms())
}

/// The turns that wrote a file, by their end events. None: the turn has not ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Made {
    /// The turn that made it.
    first: Option<i64>,
    /// The last one that wrote it.
    last: Option<i64>,
}

enum Seen {
    /// The `Write` call that has no answer yet.
    Asked(String),
    /// It was there before the agent wrote it, as far as the log says.
    Theirs,
    Agents(Made),
}

/// The files in `dir` that the agent's own calls made after event `after`.
pub(crate) fn made(events: &[StoredEvent], after: i64, dir: &Path) -> HashMap<String, Made> {
    let mut seen: HashMap<String, Seen> = HashMap::new();
    let mut asked: HashMap<&str, String> = HashMap::new();
    for stored in events.iter().filter(|stored| stored.seq > after) {
        match &stored.event {
            WbEvent::Tool { id, name, input, .. } => {
                let writes = FILE_TOOLS.contains(&name.as_str());
                let named = ["file_path", "notebook_path"]
                    .iter()
                    .find_map(|field| input.get(field)?.as_str());
                let Some(path) = named
                    .and_then(|path| inside(path, dir))
                    .filter(|_| writes || name == "Read")
                else {
                    continue;
                };
                match seen.get_mut(&path) {
                    Some(Seen::Agents(made)) if writes => made.last = None,
                    Some(_) => {}
                    // An agent reads a file first when it is there already.
                    None if name != "Write" => drop(seen.insert(path, Seen::Theirs)),
                    None => {
                        asked.insert(id, path.clone());
                        seen.insert(path, Seen::Asked(id.clone()));
                    }
                }
            }
            WbEvent::ToolResult { id, is_error, .. } => {
                let Some(file) = asked.remove(id.as_str()).and_then(|path| seen.get_mut(&path)) else {
                    continue;
                };
                if matches!(file, Seen::Asked(call) if call == id) {
                    *file = match is_error {
                        true => Seen::Theirs,
                        false => Seen::Agents(Made::default()),
                    };
                }
            }
            WbEvent::TurnEnd { .. } => {
                for file in seen.values_mut() {
                    if let Seen::Agents(made) = file {
                        made.first.get_or_insert(stored.seq);
                        made.last.get_or_insert(stored.seq);
                    }
                }
            }
            _ => {}
        }
    }
    let agents = |(path, seen)| match seen {
        Seen::Agents(made) => Some((path, made)),
        _ => None,
    };
    seen.into_iter().filter_map(agents).collect()
}

/// `path` as git names it in `dir`. None: it is not in `dir`, or its name alone does not say so.
fn inside(path: &str, dir: &Path) -> Option<String> {
    let path = Path::new(path);
    let real = path.is_absolute().then(|| dir.canonicalize().ok()).flatten();
    let path = match path.is_absolute() {
        true => path
            .strip_prefix(dir)
            .ok()
            .or_else(|| path.strip_prefix(real.as_deref()?).ok())?,
        false => path,
    };
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Takes the files that must stay out of `steps`, and answers their paths. `names`: the session's checkpoints, sorted. A
/// new file goes when the checkpoint before its first turn did not have it, and it is as its last turn left it. An older
/// one comes back, unless something is there that the snapshot of now does not have. `put`: what a restore brought back,
/// when this takes the restore back.
pub(crate) fn keep_others(
    dir: &Path,
    names: &[String],
    steps: &mut Vec<RevertStep>,
    made: &HashMap<String, Made>,
    put: &HashMap<String, String>,
) -> Result<Vec<String>> {
    let mut before: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut left: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for step in steps.iter().filter(|step| !step.kept) {
        let turns = made.get(&step.path).and_then(|made| made.first.zip(made.last));
        let Some((first, last)) = turns else { continue };
        if let (Ok((from, _)), Ok((_, to))) = (turn_refs(names, first), turn_refs(names, last)) {
            before.entry(from).or_default().push(&step.path);
            left.entry(to).or_default().push(&step.path);
        }
    }
    let mut was_there = HashMap::new();
    for (checkpoint, paths) in &before {
        was_there.extend(git::entries(dir, checkpoint, paths)?);
        let skipped = git::left_out(dir, checkpoint)?;
        let unknown = paths
            .iter()
            .filter(|path| crate::checkpoint_scope::kept(path, &skipped));
        was_there.extend(unknown.map(|path| (path.to_string(), String::new())));
    }
    let mut as_left = HashMap::new();
    for (checkpoint, paths) in &left {
        as_left.extend(git::entries(dir, checkpoint, paths)?);
    }
    let goes = |step: &RevertStep| {
        let unseen = || step.is_missing() && a_file_of(dir, Path::new(&step.path));
        step.kept && !unseen()
            || !step.kept
                && step.is_plain_file()
                && repository_over(dir, Path::new(&step.path)).is_none()
                && (put.get(&step.path) == Some(&step.now)
                    || !was_there.contains_key(&step.path) && as_left.get(&step.path) == Some(&step.now))
    };
    let stays = steps
        .iter()
        .filter(|step| !goes(step))
        .map(|step| step.path.clone())
        .collect();
    steps.retain(|step| goes(step));
    Ok(stays)
}

fn a_file_at(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|there| !there.is_dir())
}

/// There is a file at `path`, and it is one of `dir`'s own: not in a repository inside it, and not behind a link.
fn a_file_of(dir: &Path, path: &Path) -> bool {
    let mut above = path.ancestors().skip(1).filter(|folder| !folder.as_os_str().is_empty());
    a_file_at(&dir.join(path))
        && repository_over(dir, path).is_none()
        && above.all(|folder| std::fs::symlink_metadata(dir.join(folder)).is_ok_and(|there| there.is_dir()))
}

/// The folder over `path` in `dir` that is a repository of its own, or a worktree or a submodule.
fn repository_over<'a>(dir: &Path, path: &'a Path) -> Option<&'a Path> {
    let mut above = path.ancestors().skip(1).filter(|folder| !folder.as_os_str().is_empty());
    above.find(|folder| std::fs::symlink_metadata(dir.join(folder).join(".git")).is_ok())
}

/// What stays, and is where one of `steps` must put a file. git would replace it without a word.
fn in_the_way<'a>(dir: &Path, steps: &'a [RevertStep]) -> Option<(PathBuf, &'a str)> {
    let gone = steps.iter().filter(|step| !step.kept);
    let gone: HashSet<&Path> = gone.map(|step| Path::new(&step.path)).collect();
    steps.iter().filter(|step| step.kept).find_map(|step| {
        let path = Path::new(&step.path);
        if let Some(repository) = repository_over(dir, path) {
            return Some((repository.to_path_buf(), step.path.as_str()));
        }
        let mut above: Vec<&Path> = path.ancestors().skip(1).collect();
        above.reverse();
        for folder in above.into_iter().filter(|folder| !folder.as_os_str().is_empty()) {
            match std::fs::symlink_metadata(dir.join(folder)) {
                Ok(there) if there.is_dir() => {}
                Ok(_) if !gone.contains(folder) => return Some((folder.to_path_buf(), step.path.as_str())),
                _ => return None,
            }
        }
        let blocks = match step.repository {
            // git leaves the folder of a repository as it is, and makes one where there is none.
            true => a_file_at(&dir.join(path)).then(|| path.to_path_buf()),
            false => a_file_in(dir, path, &gone),
        };
        Some((blocks?, step.path.as_str()))
    })
}

/// Something in the folder at `path` that is no folder itself and is not `gone`. None: `path` is no folder, or it holds
/// nothing else.
fn a_file_in(dir: &Path, path: &Path, gone: &HashSet<&Path>) -> Option<PathBuf> {
    let mut folders = vec![path.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if !std::fs::symlink_metadata(dir.join(&folder)).is_ok_and(|there| there.is_dir()) {
            continue;
        }
        // One that cannot be read may hold something.
        let Ok(entries) = std::fs::read_dir(dir.join(&folder)) else {
            return Some(folder);
        };
        for entry in entries {
            let Ok(entry) = entry else { return Some(folder) };
            let inside = folder.join(entry.file_name());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(inside),
                _ if gone.contains(inside.as_path()) => {}
                _ => return Some(inside),
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "made_files_tests.rs"]
mod tests;
