//! What a setup script's row does in a Code session (`nexus_desktop_transcript::setup_row` draws it): a click opens its
//! output, and Stop ends a script that runs.

use super::{View, Workspace};
use crate::palette::Palette;
use gpui_kit::*;
use nexus_desktop_transcript::setup_row::{SetupState, setup_row};
use nexus_workbench::setup_timeline::SetupRow;

impl Workspace {
    pub(super) fn render_setup_row(
        &self,
        ix: usize,
        row: &SetupRow,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let View::Code(view) = &self.view else {
            return div().into_any_element();
        };
        let key = format!("setup:{}", row.id);
        let (thread, stop_key) = (view.id.clone(), key.clone());
        let state = SetupState {
            open: view.open_tools.contains(&key),
            stopping: view.moving.contains(&key),
            scroll: view.setup_scrolls.get(&row.id),
        };
        setup_row(
            ix,
            row,
            state,
            palette,
            cx.listener(move |this, _, _, cx| {
                if let View::Code(view) = &mut this.view {
                    if !view.open_tools.remove(&key) {
                        view.open_tools.insert(key.clone());
                    }
                    view.list.remeasure_items(ix..ix + 1);
                }
                cx.notify();
            }),
            Some(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.stop_setup(&thread, &stop_key, cx);
            })),
        )
    }

    /// Stop the setup script that `key` names in session `thread`.
    fn stop_setup(&mut self, thread: &str, key: &str, cx: &mut Context<Self>) {
        let Some(runs) = self.runs(thread) else {
            self.refuse_read_only(cx);
            cx.notify();
            return;
        };
        if let View::Code(view) = &mut self.view {
            view.moving.insert(key.to_string());
        }
        let pending = runs.call("wb_setup_stop", serde_json::json!({ "threadId": thread }));
        let key = key.to_string();
        cx.spawn(async move |this, cx| {
            let result = pending
                .await
                .unwrap_or_else(|_| Err("The Stop answer was lost.".into()));
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = result {
                    if let View::Code(view) = &mut this.view {
                        view.moving.remove(&key);
                    }
                    this.composer.pass_note(error, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
