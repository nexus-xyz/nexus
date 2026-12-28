//! An agent's request to run a Confirm-tier app action (delete a session), as a card over the composer of the
//! session that asked, modelled on the session-start card (`session_start.rs`): Approve runs it, Decline refuses it.
//! Either answer reaches the agent as a message (`nexus_workbench::app_actions::confirm`). The workspace follows the
//! open session's requests and sends the answers (`session_start.rs`, beside the session-start card). An agent's
//! request to turn a schedule on shows the schedule whole (`schedule_card.rs`), and answers Turn on or Not now.
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::app_actions::ActionRequest;
use nexus_workbench::hidden_chars::show_hidden;
use nexus_workbench::schedules::approval::{ACTION as SCHEDULE_ON, ScheduleCard};
use nexus_workbench::session_choice::Preference;

use super::Workspace;
use super::code_dock::{answer_button, card, card_head};
use crate::palette::Palette;

pub(super) use nexus_desktop_code_view::action_card::{ActionCard, ActionTarget};

/// What the card says of `request`: its question and its detail, hidden characters written out.
fn words(request: &ActionRequest) -> (String, String) {
    let shown = |text: &str| show_hidden(text).into_owned();
    (shown(&request.question), shown(&request.detail))
}

/// The shared card over the composer. The caller supplies the decision handlers.
pub(super) fn render_action_card(
    action: &ActionCard,
    target: &ActionTarget,
    request: &ActionRequest,
    count: usize,
    palette: Palette,
    mark: Option<AnyElement>,
) -> Stateful<Div> {
    let sending = action.sending();
    let show_action = !matches!(
        request.action.as_str(),
        nexus_workbench::app_actions::mcp::ADD | nexus_workbench::app_actions::acp_setup::PROPOSE | SCHEDULE_ON
    );
    let card_id = SharedString::from(format!(
        "action-request-{}-{}-{sending}",
        target.session, target.request
    ));
    let (title, detail) = words(request);
    let head = match mark {
        Some(mark) => nexus_desktop_ui::card_buttons::marked_card_head(mark, title).into_any_element(),
        None => card_head(Lucide::TriangleAlert, title, palette).into_any_element(),
    };
    card(palette)
        .id(card_id)
        .track_focus(&action.focus)
        .child(
            h_flex()
                .gap(px(8.))
                .child(div().flex_1().child(head))
                .when(count > 1, |row| row.child(format!("{count} requests"))),
        )
        .child(div().text_color(palette.muted).child(detail))
        .when(show_action, |card| {
            card.child(div().text_color(palette.muted).child(format!(
                "This session's agent asks to run {}.",
                show_hidden(&request.action)
            )))
        })
        .when(action.missed(), |card| {
            card.child(super::session_start::missed_line(palette))
        })
}

/// The card over the composer for `request`, the open session's oldest of `count`.
pub(super) fn render_app_action_card(
    action: &ActionCard,
    request: &ActionRequest,
    count: usize,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let sending = action.sending();
    let mcp_setup = request.action == nexus_workbench::app_actions::mcp::ADD;
    // A schedule turns on only with a click on Turn on: Esc still answers Not now.
    let schedule_on = request.action == SCHEDULE_ON;
    let Some(target) = action.render_target(&request.id) else {
        return div().into_any_element();
    };
    let key = target.clone();
    let decline = target.clone();
    let approve = target.clone();
    let schedule =
        ScheduleCard::of(request).map(|card| super::schedule_card::render_schedule(&card, action.details, palette, cx));
    render_action_card(action, target, request, count, palette, None)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if let Some(choice) = this.code_state.card_input.answer(event, cx)
                && !sending
                && !(schedule_on && choice == Preference::New)
            {
                this.answer_action_request(&key, choice == Preference::New, cx);
            }
        }))
        .children(schedule)
        .child(
            h_flex()
                .gap(px(8.))
                .justify_end()
                .child(action.bind(
                    answer_button(
                        "action-decline",
                        if schedule_on { "Not now  Esc" } else { "Decline  Esc" },
                        false,
                        !sending,
                        palette,
                    ),
                    cx.listener(move |this, _, _, cx| {
                        if !sending {
                            this.answer_action_request(&decline, false, cx)
                        }
                    }),
                ))
                .child(
                    action.bind_aimed(
                        "action-approve",
                        answer_button(
                            "action-approve",
                            if sending {
                                "Working…"
                            } else if schedule_on {
                                "Turn on"
                            } else if mcp_setup {
                                "Save disabled  Ctrl/⌘↵"
                            } else {
                                "Approve  Ctrl/⌘↵"
                            },
                            true,
                            !sending,
                            palette,
                        )
                        .debug_selector(|| "action-approve".into()),
                        cx.listener(move |this, _, _, cx| {
                            if !sending {
                                this.answer_action_request(&approve, true, cx)
                            }
                        }),
                    ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "action_card_tests.rs"]
pub(super) mod tests;
