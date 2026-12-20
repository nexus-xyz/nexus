//! The page's project memory: each synced project's notes, and the edits that wait for the person. The app syncs them
//! (`nexus_desktop_services::project_memory`); the page reads the caches and settles the review here. It shows while
//! `NEXUS_UI_PROJECT_MEMORY` is on, whether or not local memory is on.

use std::io;
use std::path::PathBuf;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::project::{Kept, Op, OpKind, OpState, ProjectCache, SyncState};

use super::SharedMemory;
use crate::palette::Palette;
use crate::ui;

/// One synced project, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProjectNotes {
    pub name: String,
    pub cache: PathBuf,
    pub notes: Vec<NoteRow>,
    pub review: Vec<ReviewRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NoteRow {
    pub title: String,
    pub preview: String,
    /// "Not sent yet" or "Waits for you"; None once synced.
    pub state: Option<&'static str>,
}

/// An edit Gateway didn't take, and what the person can do with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReviewRow {
    pub op_id: String,
    pub title: String,
    pub why: &'static str,
    /// The note's revision as the page showed it, for Keep mine.
    pub shown: Option<i64>,
    pub keep: bool,
    pub save_as_new: bool,
}

/// What the person chose for an edit in review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Settle {
    KeepMine,
    SaveAsNew,
    Discard,
}

/// Reads every synced project's notes and review, off the UI thread. None while the flag is off.
pub(super) fn read() -> Vec<ProjectNotes> {
    if !crate::services::config::project_memory_enabled() {
        return Vec::new();
    }
    nexus_workbench::project_memory_launch::ready()
        .into_iter()
        .filter_map(|(name, cache)| match load(name, cache) {
            Ok(project) => project,
            Err(error) => {
                log::warn!("project memory: a cache did not read: {}", error.kind());
                None
            }
        })
        .collect()
}

pub(super) fn load(name: String, cache: PathBuf) -> io::Result<Option<ProjectNotes>> {
    let Some(opened) = ProjectCache::open_existing(&cache)? else {
        return Ok(None);
    };
    let notes = opened
        .notes()?
        .into_iter()
        .map(|view| NoteRow {
            title: view.note.title.clone(),
            preview: nexus_agent_memory::preview(&view.note.body),
            state: match view.state {
                SyncState::Synced => None,
                SyncState::Pending => Some("Not sent yet"),
                SyncState::Review => Some("Waits for you"),
            },
        })
        .collect();
    let mut review = Vec::new();
    for op in opened.review()? {
        let shown = opened.note(&op.note_id)?.map(|view| view.note.revision);
        review.push(review_row(&op, shown));
    }
    Ok(Some(ProjectNotes {
        name,
        cache,
        notes,
        review,
    }))
}

/// How an edit in review reads, and which choices it has. `shown` is the note's live revision, None when it is gone.
pub(super) fn review_row(op: &Op, shown: Option<i64>) -> ReviewRow {
    let deleted = matches!(op.state, OpState::Conflict { deleted: true, .. });
    let why = match (&op.state, op.kind) {
        (OpState::Conflict { deleted: true, .. }, _) => "Deleted elsewhere since this edit.",
        (OpState::Conflict { .. }, OpKind::Delete) => "Changed elsewhere since you deleted it.",
        (OpState::Conflict { .. }, _) => "Changed elsewhere since this edit.",
        (OpState::Expired, _) => "Not sent within 29 days.",
        (OpState::Refused(_), _) => "The project didn't take this change.",
        (OpState::Pending, _) => "Waiting to be sent.",
    };
    let has_text = op.draft.is_some();
    ReviewRow {
        op_id: op.op_id.clone(),
        title: op
            .draft
            .as_ref()
            .map(|draft| draft.title.clone())
            .unwrap_or_else(|| "Delete a note".into()),
        why,
        shown,
        // A delete of a note that is gone has nothing to keep; a draft whose note is gone saves as a new note.
        keep: shown.is_some() && !deleted,
        save_as_new: has_text && (shown.is_none() || deleted),
    }
}

/// Settle `op_id` in `cache` as the person chose; answers what the page says.
pub(super) fn settle(cache: &std::path::Path, op_id: &str, shown: Option<i64>, choice: Settle) -> io::Result<String> {
    let Some(mut opened) = ProjectCache::open_existing(cache)? else {
        return Ok("This project's memory is gone from this computer.".into());
    };
    Ok(match choice {
        Settle::KeepMine => match opened.keep_mine(op_id, shown)? {
            Kept::Queued(_) => "Your edit is queued again.".into(),
            Kept::Gone => "Nothing left to send.".into(),
            Kept::Purged => "The project's notes were deleted, so there is nothing left to delete.".into(),
            Kept::NoteGone => "The note is gone. Save yours as a new note, or discard it.".into(),
        },
        Settle::SaveAsNew => match opened.save_as_new(op_id)? {
            Some(_) => "Saved as a new note. It will be sent shortly.".into(),
            None => "Nothing left to save.".into(),
        },
        Settle::Discard => {
            opened.discard(op_id)?;
            "Your edit is discarded.".into()
        }
    })
}

impl SharedMemory {
    fn settle_review(&mut self, cache: PathBuf, row: &ReviewRow, choice: Settle, cx: &mut Context<Self>) {
        let (op_id, shown) = (row.op_id.clone(), row.shown);
        self.operate(move |_, _| settle(&cache, &op_id, shown, choice).map(Some), cx);
    }

    /// Each synced project's notes, with its edits in review first.
    pub(super) fn project_memory(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.snapshot.project_memory.is_empty() {
            return None;
        }
        let mut page = v_flex().gap_3();
        for (index, project) in self.snapshot.project_memory.iter().enumerate() {
            let review = project.review.iter().enumerate().map(|(row_index, row)| {
                let choice = |label: &'static str, key: &str, choice: Settle, cx: &mut Context<Self>| {
                    let (cache, row) = (project.cache.clone(), row.clone());
                    let selector = format!("project-memory-{index}-{row_index}-{key}");
                    ui::ghost_button(SharedString::from(selector.clone()), label, palette)
                        .debug_selector(move || selector.clone())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.settle_review(cache.clone(), &row, choice, cx)),
                        )
                };
                let actions = h_flex()
                    .gap_2()
                    .when(row.keep, |actions| {
                        actions.child(choice("Keep mine", "keep", Settle::KeepMine, cx))
                    })
                    .when(row.save_as_new, |actions| {
                        actions.child(choice("Save as new", "new", Settle::SaveAsNew, cx))
                    })
                    .child(choice("Discard", "discard", Settle::Discard, cx));
                Some(ui::setting_row(row.title.clone(), row.why, actions, palette).into_any_element())
            });
            let notes = project.notes.iter().map(|note| {
                let detail = match note.state {
                    Some(state) => format!("{state} · {}", note.preview),
                    None => note.preview.clone(),
                };
                Some(ui::setting_row(note.title.clone(), detail, div(), palette).into_any_element())
            });
            page = page.child(ui::group_head(format!("{} · project memory", project.name), palette));
            if !project.review.is_empty() {
                page = page
                    .child(ui::footnote("These edits wait for you.", palette))
                    .child(ui::group(review.collect::<Vec<_>>(), palette));
            }
            page = if project.notes.is_empty() {
                page.child(ui::footnote("No notes yet.", palette))
            } else {
                page.child(ui::group(notes.collect::<Vec<_>>(), palette))
            };
        }
        Some(page)
    }
}
