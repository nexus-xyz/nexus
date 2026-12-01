//! Move to… and Copy to… for one note: All projects or a repository. Notes never move on their own, so this is how
//! the person fixes a note saved in the wrong place.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::{Destination, Scope};
use uuid::Uuid;

use super::SharedMemory;
use super::view::pill;
use crate::pages::ui;
use crate::palette::Palette;

/// The note being moved or copied, and where to.
pub(super) struct Moving {
    pub id: Uuid,
    pub to: Option<Destination>,
}

impl SharedMemory {
    pub(super) fn start_moving(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.moving = Some(Moving { id, to: None });
        self.editor = None;
        self.confirming_forget = None;
        cx.notify();
    }

    /// Move (or copy) the note under the store lock; the page reads the notes again after.
    pub(super) fn finish_moving(&mut self, copy: bool, cx: &mut Context<Self>) {
        let Some(Moving { id, to: Some(to) }) = self.moving.take() else {
            return;
        };
        self.operate(
            move |store, _| {
                let moved = if copy {
                    store.copy_to(id, &to)?
                } else {
                    store.move_to(id, &to)?
                };
                let note = moved.ok_or_else(|| std::io::Error::other("That note was not found."))?;
                let done = if copy { "Copied" } else { "Moved" };
                Ok(Some(format!(
                    "{done} the note to {}.",
                    super::filter::place(&note.scope)
                )))
            },
            cx,
        );
    }

    /// The panel under the list: where to, then Move or Copy.
    pub(super) fn moving_panel(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let moving = self.moving.as_ref()?;
        let row = self.snapshot.entries.iter().find(|row| row.entry.id == moving.id)?;
        let here = &row.entry.scope;
        let choice = |id: SharedString, text: String, to: Destination, cx: &mut Context<Self>| {
            let picked = moving.to.as_ref() == Some(&to);
            pill(id.clone(), text, picked, palette)
                .debug_selector(move || id.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(moving) = this.moving.as_mut() {
                        moving.to = Some(to.clone());
                        cx.notify();
                    }
                }))
        };
        let mut places = h_flex().flex_wrap().gap_2();
        if matches!(here, Scope::Repository(_)) {
            places = places.child(choice(
                "memory-move-all".into(),
                "All projects".into(),
                Destination::AllProjects,
                cx,
            ));
        }
        for (index, repository) in self.snapshot.repositories.iter().enumerate() {
            if *here == Scope::Repository(repository.key.clone()) {
                continue;
            }
            places = places.child(choice(
                format!("memory-move-{index}").into(),
                repository.title.clone(),
                Destination::Repository(repository.key.clone()),
                cx,
            ));
        }
        let ready = moving.to.is_some() && !self.busy;
        let action = |id: &'static str, text: &'static str, copy: bool, cx: &mut Context<Self>| {
            let button = if copy {
                ui::ghost_button(id, text, palette)
            } else {
                ui::button(id, text, palette)
            };
            button
                .debug_selector(move || id.into())
                .when(!ready, |button| button.opacity(0.5))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if ready {
                        this.finish_moving(copy, cx);
                    }
                }))
        };
        Some(
            v_flex()
                .gap_2()
                .child(ui::footnote(
                    format!(
                        "Choose where to move or copy “{}”. To pick a repository with no notes yet, choose its \
                         folder above first.",
                        row.preview
                    ),
                    palette,
                ))
                .child(places)
                .child(
                    h_flex()
                        .gap_2()
                        .child(action("memory-move", "Move", false, cx))
                        .child(action("memory-copy", "Copy", true, cx))
                        .child(
                            ui::ghost_button("memory-move-cancel", "Cancel", palette).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.moving = None;
                                    cx.notify();
                                },
                            )),
                        ),
                ),
        )
    }
}
