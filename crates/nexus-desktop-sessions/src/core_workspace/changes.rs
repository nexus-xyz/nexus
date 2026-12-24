//! What changed in a session's folder, as the patch that the Changes view reads.

use std::fmt::Write as _;

use nexus_protocol::args::ListSessionEventsArgs;
use nexus_protocol::ops::{GetSessionChanges, ListSessionDiffs, ListSessionEvents};
use nexus_protocol::session::EventBody;
use nexus_protocol::wire::Seq;
use nexus_protocol::workspace::{Against, ChangeStatus, FileDiff, GetSessionChangesArgs, ListSessionDiffsArgs};
use nexus_workbench::event::WbEvent;
use nexus_workbench::turn_files::{FileStatus, TurnFile};
use serde_json::{Value, json};

use super::{CoreWorkspace, Got, Miss, json, said, text};

/// The most of a patch shown at once.
const MOST: usize = nexus_workbench::MAX_DIFF;

impl CoreWorkspace {
    /// `wb_changes`: the whole session, or the turn that ended at event `turn`.
    pub(super) async fn changes(&self, args: &Value) -> Got<Value> {
        let against = match args["turn"].as_u64() {
            Some(end) => self.turn_at(end).await?,
            None => Against::Session,
        };
        self.patch(against).await
    }

    /// `wb_diff`: what a [`nexus_workbench::DiffSource`] names.
    pub(super) async fn diff(&self, args: &Value) -> Got<Value> {
        let source = &args["source"];
        let against = match text(source, "kind")? {
            "branch" => Against::Base,
            "uncommitted" => Against::Head,
            "commit" => Against::Commit {
                id: text(source, "id")?.to_owned(),
            },
            _ => return Err(Miss::Elsewhere),
        };
        self.patch(against).await
    }

    async fn patch(&self, against: Against) -> Got<Value> {
        let (diffs, cut) = self.diffs(against, None, MOST).await?;
        let mut diff = String::new();
        for file in &diffs {
            write_file(&mut diff, file);
        }
        let truncated = cut_patch(&mut diff, MOST) || cut || diffs.iter().any(|file| file.too_large);
        Ok(json!({ "diff": diff, "truncated": truncated }))
    }

    /// The changed files with their lines, until these are over `most` bytes, and whether more follow.
    pub(super) async fn diffs(&self, against: Against, repo: Option<&str>, most: usize) -> Got<(Vec<FileDiff>, bool)> {
        let mut args = ListSessionDiffsArgs {
            session: self.session.clone(),
            against,
            cursor: None,
            limit: None,
            repo: repo.map(str::to_owned),
        };
        let (mut diffs, mut bytes) = (Vec::new(), 0);
        loop {
            let page = self.read::<ListSessionDiffs>(&args).await?;
            let hunks = page.diffs.iter().flat_map(|file| &file.hunks);
            bytes += hunks
                .flat_map(|hunk| &hunk.lines)
                .map(|line| line.len() + 1)
                .sum::<usize>();
            diffs.extend(page.diffs);
            args.cursor = page.next;
            if args.cursor.is_none() || bytes > most {
                return Ok((diffs, args.cursor.is_some()));
            }
        }
    }

    /// The turn that ended at event `end`.
    async fn turn_at(&self, end: u64) -> Got<Against> {
        let args = ListSessionEventsArgs {
            session: self.session.clone(),
            after: Seq(end.saturating_sub(1)),
            limit: Some(1),
            ..ListSessionEventsArgs::default()
        };
        let page = self.read::<ListSessionEvents>(&args).await?;
        let event = page.events.into_iter().find(|event| event.seq == Seq(end));
        let turn = event.and_then(|event| match event.event {
            EventBody::Known(known) => match *known {
                WbEvent::TurnEnd { turn_id, .. } => Some(turn_id),
                _ => None,
            },
            _ => None,
        });
        match turn {
            Some(turn) => Ok(Against::Turn { turn }),
            None => said("That turn's changes weren't recorded."),
        }
    }

    /// `wb_turn_files`: the files that a turn changed, with no lines.
    pub(super) async fn turn_files(&self, args: &Value) -> Got<Value> {
        let end = args["turn"].as_u64().ok_or(Miss::Elsewhere)?;
        let mut args = GetSessionChangesArgs {
            session: self.session.clone(),
            against: self.turn_at(end).await?,
            cursor: None,
            limit: None,
            repo: None,
        };
        let mut files = Vec::new();
        loop {
            let page = self.read::<GetSessionChanges>(&args).await?;
            files.extend(page.files.into_iter().map(|file| TurnFile {
                path: file.path,
                added: file.added,
                removed: file.removed,
                status: match file.status {
                    ChangeStatus::Added => FileStatus::Added,
                    ChangeStatus::Deleted => FileStatus::Deleted,
                    ChangeStatus::Renamed => FileStatus::Renamed,
                    _ => FileStatus::Modified,
                },
            }));
            args.cursor = page.next;
            if args.cursor.is_none() {
                return json(files);
            }
        }
    }
}

/// `file`'s part of a patch, as git writes it.
pub(super) fn write_file(patch: &mut String, file: &FileDiff) {
    let (changed, new) = (&file.file, &file.file.path);
    let old = changed.from.as_ref().unwrap_or(new);
    let _ = writeln!(patch, "diff --git a/{old} b/{new}");
    let (mut before, mut after) = (format!("a/{old}"), format!("b/{new}"));
    match changed.status {
        ChangeStatus::Added => {
            patch.push_str("new file mode 100644\n");
            before = "/dev/null".into();
        }
        ChangeStatus::Deleted => {
            patch.push_str("deleted file mode 100644\n");
            after = "/dev/null".into();
        }
        ChangeStatus::Renamed => {
            let _ = writeln!(patch, "rename from {old}\nrename to {new}");
        }
        _ => {}
    }
    if changed.binary {
        let _ = writeln!(patch, "Binary files {before} and {after} differ");
    }
    if file.hunks.is_empty() {
        return;
    }
    let _ = writeln!(patch, "--- {before}\n+++ {after}");
    for hunk in &file.hunks {
        // As git writes it: no count for one line.
        let range = |start: u32, lines: u32| match lines {
            1 => start.to_string(),
            _ => format!("{start},{lines}"),
        };
        let (old, new) = (
            range(hunk.old_start, hunk.old_lines),
            range(hunk.new_start, hunk.new_lines),
        );
        let _ = write!(patch, "@@ -{old} +{new} @@");
        if let Some(heading) = &hunk.heading {
            let _ = write!(patch, " {heading}");
        }
        patch.push('\n');
        for line in &hunk.lines {
            patch.push_str(line);
            patch.push('\n');
        }
    }
}

/// Cuts `patch` after its last whole line in `most` bytes. Whether it was longer.
pub(super) fn cut_patch(patch: &mut String, most: usize) -> bool {
    let cut = nexus_workbench::git::cut_at(patch, most);
    if cut && let Some(end) = patch.rfind('\n') {
        patch.truncate(end + 1);
    }
    cut
}
