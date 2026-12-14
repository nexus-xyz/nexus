//! An agent's request to run a Confirm-tier app action (delete a session), as a card over the composer of the
//! session that asked, modelled on the session-start card (`session_start.rs`): Approve runs it, Decline refuses it.
//! Either answer reaches the agent as a message (`nexus_workbench::app_actions::confirm`). The workspace follows the
//! open session's requests and sends the answers (`session_start.rs`, beside the session-start card).
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::app_actions::ActionRequest;
use nexus_workbench::session_choice::{ChoiceKey, Preference, shortcut};

use super::Workspace;
use super::code_dock::{answer_button, card, card_head};
use crate::palette::Palette;

pub(super) use nexus_desktop_code_view::action_card::{ActionCard, ActionTarget};

/// The card over the composer for `request`, the open session's oldest of `count`.
pub(super) fn render_action_card(
    action: &ActionCard,
    request: &ActionRequest,
    count: usize,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let sending = action.sending();
    let Some(target) = action.target.as_ref().filter(|target| target.request == request.id) else {
        return div().into_any_element();
    };
    let key = target.clone();
    let decline = target.clone();
    let approve = target.clone();
    // Scope GPUI's pending mouse press to this card across redraws.
    let card_id = SharedString::from(format!(
        "action-request-{}-{}-{sending}",
        target.session, target.request
    ));
    card(palette)
        .id(card_id)
        .track_focus(&action.focus)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            let mods = event.keystroke.modifiers;
            // The session-start card's keys: Esc declines, Ctrl/⌘↵ approves.
            let approve = shortcut(ChoiceKey {
                key: &event.keystroke.key,
                control: mods.control,
                command: mods.platform,
                alt: mods.alt,
                shift: mods.shift,
                ..Default::default()
            })
            .map(|choice| choice == Preference::New);
            if let Some(approve) = approve {
                cx.stop_propagation();
                if !sending && !event.is_held {
                    this.answer_action_request(&key, approve, cx);
                }
            }
        }))
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .child(card_head(Lucide::TriangleAlert, request.question.clone(), palette)),
                )
                .when(count > 1, |row| row.child(format!("{count} requests"))),
        )
        .child(div().text_color(palette.muted).child(request.detail.clone()))
        .child(
            div()
                .text_color(palette.muted)
                .child(format!("This session's agent asks to run {}.", request.action)),
        )
        .child(
            h_flex()
                .gap(px(8.))
                .justify_end()
                .child(
                    answer_button("action-decline", "Decline  Esc", false, !sending, palette).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if !sending {
                                this.answer_action_request(&decline, false, cx)
                            }
                        },
                    )),
                )
                .child(
                    answer_button(
                        "action-approve",
                        if sending { "Working…" } else { "Approve  Ctrl/⌘↵" },
                        true,
                        !sending,
                        palette,
                    )
                    .debug_selector(|| "action-approve".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !sending {
                            this.answer_action_request(&approve, true, cx)
                        }
                    })),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "action_card_tests.rs"]
mod tests;
