//! The tray of tool requests above the composer: a row per request, the open one with what it runs, and its answers in
//! the footer. The app keeps the queue ([`super::queue`]) and does what a click says ([`RequestAct`]).

use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::aimed::aimed;
use nexus_desktop_ui::buttons::{focusable, ghost_button, permission_button};
use nexus_desktop_ui::card_buttons::{reason_field, text_button};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::permission_cards::{
    RequestHeading, allow_button, card_actions, card_footer, exact_request, needs_header, request_error,
    request_folder, request_head, request_reason,
};
use nexus_session_types::event::ApprovalReview;
use nexus_session_types::tool_rows::shows_whole_line;
use serde_json::Value;

use super::preview::complete_action;
use super::queue::PermissionQueue;
use super::words::{ALLOW, ALLOW_ALWAYS, ALLOW_SESSION, DENY, DENY_WITH_REASON};
use crate::permission_input::payload_for_review;

/// The answers the agent takes for a request. Only these show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    pub allow: bool,
    /// "Allow for this session".
    pub session: bool,
    pub deny: bool,
}

/// A request's row, and its card when it is the open one.
pub struct Request<'a> {
    pub id: &'a str,
    pub agent: Option<nexus_session_types::event::SessionAgent>,
    pub tool: &'a str,
    pub summary: &'a str,
    pub description: Option<&'a str>,
    pub input: &'a Value,
    pub review: ApprovalReview,
    /// The folder it runs in.
    pub cwd: Option<String>,
    /// Its answer is on its way.
    pub busy: bool,
    pub choices: Choices,
    /// What the open request's card shows. None: the request is closed.
    pub open: Option<OpenRequest<'a>>,
}

/// What the open request's card shows past its row.
pub struct OpenRequest<'a> {
    /// The agent's mark.
    pub mark: AnyElement,
    /// "Claude Code wants to run a command".
    pub title: String,
    /// Why the last answer failed.
    pub error: Option<&'a str>,
    /// "Allow always…" shows, and opens the rules.
    pub rules: bool,
    /// "Deny with a reason…" shows.
    pub reasons: bool,
    /// The reason's field, once that opened it.
    pub reason: Option<&'a Entity<InputState>>,
    /// Allow's focus: Enter on it allows.
    pub allow: &'a FocusHandle,
    /// Where the session runs: "On a cloud machine".
    pub place: String,
}

/// What a click on a request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestAct {
    /// Open its card, or close it.
    Toggle,
    Allow,
    AllowSession,
    Deny,
    /// Allow and Deny on a closed request's row.
    QuickAllow,
    QuickDeny,
    /// Open the rules behind "Allow always…", or close them.
    Rules,
    /// Open the reason's field.
    Reason,
}

/// Does `act` on the request with this id.
pub type OnRequest = Rc<dyn Fn(&str, RequestAct, &mut Window, &mut App)>;

fn click(on: &OnRequest, id: &str, act: RequestAct) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let (on, id) = (on.clone(), id.to_owned());
    move |_, window, cx| on(&id, act, window, cx)
}

/// A closed request offers Review when its row cannot show everything needed to allow it.
fn quick_actions(id: &str, busy: bool, choices: Choices, complete: bool, on: &OnRequest, palette: Palette) -> Div {
    let quick = |name: &str, label: &'static str, primary: bool, act: RequestAct| {
        let id_ = SharedString::from(format!("permission-quick-{name}-{id}"));
        let selector = id_.to_string();
        let answer = click(on, id, act);
        permission_button(id_, label, primary, !busy, palette)
            .h(px(26.))
            .debug_selector(move || selector)
            .when(!busy, |button| {
                button.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    answer(event, window, cx);
                })
            })
    };
    h_flex()
        .flex_none()
        .gap(px(6.))
        .when(choices.allow, |row| {
            if complete {
                row.child(aimed(
                    "quick-allow",
                    id,
                    quick("allow", ALLOW, true, RequestAct::QuickAllow),
                ))
            } else {
                row.child(quick("review", "Review", true, RequestAct::Toggle))
            }
        })
        .when(choices.deny, |row| {
            row.child(quick("deny", DENY, false, RequestAct::QuickDeny))
        })
}

/// The request's row, with its card under it when it is open, and then the tray's footer: its answers.
pub fn request_row(request: Request<'_>, on: &OnRequest, palette: Palette) -> (AnyElement, Option<AnyElement>) {
    let Request {
        id,
        agent,
        tool,
        summary,
        description,
        input,
        review,
        cwd,
        busy,
        choices,
        open,
    } = request;
    let complete = choices.allow
        && open.is_none()
        && complete_action(agent, tool, input, cwd.as_deref())
            .is_some_and(|command| shows_whole_line(command, summary));
    let head = |title: Option<(AnyElement, String)>| {
        let open = title.is_some();
        let heading = if open {
            RequestHeading::Open
        } else if complete {
            RequestHeading::Complete
        } else {
            RequestHeading::Preview
        };
        request_head(id, tool, summary, title, heading, busy, palette)
            .on_click(click(on, id, RequestAct::Toggle))
            .when(!open, |head| {
                head.child(quick_actions(id, busy, choices, complete, on, palette))
            })
    };
    let row = v_flex().w_full().gap(px(6.));
    let Some(open) = open else {
        let row = row
            .child(head(None))
            .children(cwd.map(|cwd| request_folder(id, cwd, palette)));
        return (row.into_any_element(), None);
    };
    let link = |name: &str, label: &'static str, act: RequestAct| {
        let id_ = SharedString::from(format!("permission-{name}-{id}"));
        let selector = id_.to_string();
        text_button(id_, label, false, palette)
            .debug_selector(move || selector)
            .when(!busy, |button| button.on_click(click(on, id, act)))
    };
    let row = row
        .child(head(Some((open.mark, open.title))))
        .children(description.map(|reason| request_reason(id, reason.to_owned(), palette)))
        .child(exact_request(
            id,
            payload_for_review(agent, tool, input, review),
            palette,
        ))
        .children(cwd.map(|cwd| request_folder(id, cwd, palette).pl(px(6.)).mt(px(0.))))
        .children(open.error.map(|error| request_error(id, error.to_owned(), palette)))
        .children(open.reason.map(|reason| reason_field(reason, palette)))
        // The rules menu and the reason are second steps, on one quiet line under the request.
        .child(
            h_flex()
                .gap(px(4.))
                .when(open.rules, |line| {
                    line.child(link("always", ALLOW_ALWAYS, RequestAct::Rules))
                })
                .when(open.reasons && choices.deny && open.reason.is_none(), |line| {
                    line.child(link("reason-open", DENY_WITH_REASON, RequestAct::Reason))
                }),
        );
    let answer = |button: Stateful<Div>, name: &str, act: RequestAct| {
        let selector = format!("permission-{name}-{id}");
        button
            .debug_selector(move || selector)
            .when(!busy, |button| button.on_click(click(on, id, act)))
    };
    let name = |name: &str| SharedString::from(format!("permission-{name}-{id}"));
    let actions = card_actions()
        .when(choices.allow, |actions| {
            let button = allow_button(name("allow"), !busy, palette).track_focus(open.allow);
            actions.child(aimed("allow", id, answer(button, "allow", RequestAct::Allow)))
        })
        .when(choices.session, |actions| {
            let button = permission_button(name("session"), ALLOW_SESSION, false, !busy, palette);
            actions.child(aimed(
                "session",
                id,
                answer(button, "session", RequestAct::AllowSession),
            ))
        })
        .when(choices.deny, |actions| {
            actions.child(answer(
                ghost_button(name("deny"), DENY, palette).h(px(32.)),
                "deny",
                RequestAct::Deny,
            ))
        });
    let footer = card_footer(open.place, actions, palette).into_any_element();
    (row.into_any_element(), Some(footer))
}

/// What a click on the tray's header does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAct {
    /// Open or close the whole tray.
    Toggle,
    /// Review every request at full height, or close that.
    Review,
}

/// Does what a click on the tray's header says.
pub type OnTray = Rc<dyn Fn(TrayAct, &mut Window, &mut App)>;

/// The tray around the rows: its title with how many requests wait, the rows, and the open request's answers.
pub struct Tray<'a> {
    pub queue: &'a PermissionQueue,
    /// "2 commands need permission".
    pub label: String,
    /// How tall it may grow.
    pub limit: f32,
    /// The rows, and what comes under each.
    pub rows: Vec<AnyElement>,
    pub footer: Option<AnyElement>,
    /// The card's focus: the keys go here when no button has them.
    pub focus: &'a FocusHandle,
}

/// Whether the pane is too short for an open card, noted on the queue: its keys must not answer a card nobody sees.
pub fn fits(queue: &PermissionQueue, limit: f32) -> bool {
    let compact = limit < nexus_desktop_command_tray::REVIEW_MIN && !queue.reviewing;
    queue.compact.set(compact);
    !compact
}

pub fn tray(tray: Tray<'_>, on: &OnTray, palette: Palette) -> AnyElement {
    let Tray {
        queue,
        label,
        limit,
        rows,
        footer,
        focus,
    } = tray;
    let click = |act: TrayAct| {
        let on = on.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| on(act, window, cx)
    };
    let shown = !queue.collapsed && !queue.compact.get();
    let body = v_flex()
        .id("permission-queue")
        .track_scroll(&queue.scroll)
        .w_full()
        .min_h(px(0.))
        .max_h(px((limit - 112.).max(0.)))
        .overflow_y_scroll()
        .gap(px(4.))
        .children(rows);
    let toggle = focusable(h_flex().id("permission-group-toggle"), palette).on_click(click(TrayAct::Toggle));
    let review = (!shown || queue.reviewing).then(|| {
        let label = if queue.reviewing { "Close" } else { "Review" };
        ghost_button("permission-group-review", label, palette).on_click(click(TrayAct::Review))
    });
    let header = needs_header(toggle, shown, label, review, palette);
    div()
        .track_focus(focus)
        .child(nexus_desktop_command_tray::frame(
            "permission-tray",
            limit,
            header.into_any_element(),
            shown.then(|| body.into_any_element()),
            footer.filter(|_| shown),
            palette,
        ))
        .into_any_element()
}

#[cfg(test)]
#[path = "permission_tests.rs"]
mod tests;
