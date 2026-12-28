//! Pieces of the Code transcript that hold no state: the restore confirmation, which takes its clicks as closures, and
//! the rewind one, which the browser app shares. The app's `workspace/code_view.rs` draws them.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sessions::transcript_reading::{restore_leaves, restore_question, restore_replaces};
use nexus_desktop_ui::card_buttons::answer_button;
use nexus_desktop_ui::glass::FloatingGround;
use nexus_desktop_ui::palette::Palette;

pub use nexus_desktop_transcript::receipts::{render_receipt, render_waiting_receipt};
pub use nexus_desktop_transcript::rewind_card::render_rewind_confirm;
pub use nexus_desktop_transcript::rows::render_agent_end;

use crate::state::RestoreStep;

/// "Restore to here"'s confirmation (`revert-turn.tsx`'s popover): how many files would change, which of them
/// changed after the agent's last turn, and which new ones stay, then Cancel and Restore. A failure says why, with
/// Close.
pub fn render_restore_confirm(
    step: &RestoreStep,
    palette: Palette,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (said, failed): (SharedString, bool) = match step {
        RestoreStep::Counting => ("Checking what would change…".into(), false),
        RestoreStep::Ready(what) | RestoreStep::Restoring(what) => (restore_question(what.files).into(), false),
        RestoreStep::Failed(error) => (error.clone(), true),
    };
    let (replaces, leaves) = match step {
        RestoreStep::Ready(what) | RestoreStep::Restoring(what) => (restore_replaces(what), restore_leaves(what)),
        RestoreStep::Counting | RestoreStep::Failed(_) => (None, None),
    };
    let line = |text: String, color: Hsla| {
        div()
            .text_size(px(12.5))
            .line_height(px(18.))
            .text_color(color)
            .child(text)
    };
    let restoring = matches!(step, RestoreStep::Restoring(_));
    v_flex()
        .w(px(320.))
        .gap(px(8.))
        .p(px(12.))
        .rounded(px(12.))
        .floating_ground(12., palette.pop, false, &palette)
        .shadow_md()
        .child(
            div()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .child("Restore to this turn?"),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(if failed { palette.destructive } else { palette.muted })
                .child(said),
        )
        // Work that is not the agent's can be lost here, so this line stands out.
        .children(replaces.map(|replaces| line(replaces, palette.foreground)))
        .children(leaves.map(|leaves| line(leaves, palette.muted)))
        .child(
            h_flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    answer_button(
                        "restore-cancel",
                        if failed { "Close" } else { "Cancel" },
                        false,
                        !restoring,
                        palette,
                    )
                    .on_click(cancel),
                )
                .when(!failed, |row| {
                    row.child(
                        answer_button(
                            "restore-confirm",
                            if restoring { "Restoring…" } else { "Restore" },
                            true,
                            matches!(step, RestoreStep::Ready(_)),
                            palette,
                        )
                        .on_click(confirm),
                    )
                }),
        )
}
