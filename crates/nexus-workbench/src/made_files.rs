//! Which new files the session's agent made, so that going back with the files (`rewind.rs`) removes those and no other.
//!
//! A checkpoint says what the folder held when a turn ended, never who wrote it. The session's log does: every agent's
//! new file is a `Write` call. A file that a command made, one that the person made, and one that changed after the
//! agent's last turn with it all stay, for nothing shows that the agent made what is there now.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path};

use crate::changes_source::{FILE_TOOLS, turn_refs};
use crate::event::{StoredEvent, WbEvent};
use crate::git::{self, RevertStep};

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

/// Takes the new files that must stay out of `steps`, and answers their paths. `names`: the session's checkpoints,
/// sorted. A file goes when the checkpoint before its first turn did not have it, and it is as its last turn left it.
pub(crate) fn keep_others(
    dir: &Path,
    names: &[String],
    steps: &mut Vec<RevertStep>,
    made: &HashMap<String, Made>,
) -> Result<Vec<String>, String> {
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
        step.kept || !was_there.contains_key(&step.path) && as_left.get(&step.path) == Some(&step.now)
    };
    let stays = steps
        .iter()
        .filter(|step| !goes(step))
        .map(|step| step.path.clone())
        .collect();
    steps.retain(|step| goes(step));
    Ok(stays)
}

/// The files in `steps` that changed after the agent's last turn, and lose that change when the older ones come back.
/// Nothing shows who changed them. `names`: the session's checkpoints, sorted.
pub(crate) fn lose_edits(dir: &Path, names: &[String], steps: &[RevertStep]) -> Result<Vec<String>, String> {
    let there = |step: &&RevertStep| step.kept && !step.repository && !step.now.starts_with("000000");
    let steps: Vec<&RevertStep> = steps.iter().filter(there).collect();
    let Some(last) = names.last() else { return Ok(vec![]) };
    let paths: Vec<&str> = steps.iter().map(|step| step.path.as_str()).collect();
    let as_left = git::entries(dir, last, &paths)?;
    let edited = steps.iter().filter(|step| as_left.get(&step.path) != Some(&step.now));
    Ok(edited.map(|step| step.path.clone()).collect())
}

#[cfg(test)]
#[path = "made_files_tests.rs"]
mod tests;
