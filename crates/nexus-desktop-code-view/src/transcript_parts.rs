//! Pieces of the Code transcript that hold no state: the rewind and restore confirmations, which take their clicks as
//! closures. The app's `workspace/code_view.rs` draws them.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sessions::transcript_reading::restore_question;
use nexus_desktop_ui::card_buttons::answer_button;
use nexus_desktop_ui::glass::FloatingGround;
use nexus_desktop_ui::palette::Palette;

pub use nexus_desktop_transcript::receipts::{render_receipt, render_waiting_receipt};
pub use nexus_desktop_transcript::rows::render_agent_end;

use crate::state::{RestoreStep, Rewinding};

/// Rewind's confirmation under a message (`user-message.tsx`'s popover): what it does and what it leaves, then
/// Cancel and Rewind.
pub fn render_rewind_confirm(
    rewinding: &Rewinding,
    palette: Palette,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let busy = rewinding.busy;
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
                .child("Rewind to before this message?"),
        )
        .child(div().text_size(px(12.5)).line_height(px(18.)).text_color(palette.muted).child(
            "The prompt returns to the composer. Later messages stay visible, dimmed. Files, past commands, connector \
             changes, and pushes stay unchanged.",
        ))
        .when_some(rewinding.error.clone(), |card, error| {
            card.child(div().text_size(px(12.5)).text_color(palette.destructive).child(error))
        })
        .child(
            h_flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    answer_button("rewind-cancel", "Cancel", false, !busy, palette)
                        .on_click(cancel),
                )
                .child(
                    answer_button(
                        "rewind-confirm",
                        if busy { "Rewinding…" } else { "Rewind" },
                        true,
                        !busy,
                        palette,
                    )
                    .on_click(confirm),
                ),
        )
}

/// "Restore to here"'s confirmation (`revert-turn.tsx`'s popover): how many files would change, then Cancel and
/// Restore. A failure says why, with Close.
pub fn render_restore_confirm(
    step: &RestoreStep,
    palette: Palette,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (said, failed): (SharedString, bool) = match step {
        RestoreStep::Counting => ("Checking what would change…".into(), false),
        RestoreStep::Ready(files) | RestoreStep::Restoring(files) => (restore_question(*files).into(), false),
        RestoreStep::Failed(error) => (error.clone(), true),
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
