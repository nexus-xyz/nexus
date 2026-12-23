//! Pending tool requests above the composer. Every decision targets its original request.

use std::rc::Rc;

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::prompts::permission::{
    self, Choices, OnRequest, OnTray, OpenRequest, Request, RequestAct, Tray, TrayAct,
};
use nexus_workbench::event::Decision;
use nexus_workbench::harness::harness;

use super::code_dock::{Menu, answer_button, describe_all};
use super::code_view::{CodeView, CodeViewEvent};
use super::{View, Workspace, glyph};
use crate::code::Block;
pub(super) use crate::models::permission_rules::{
    RunsOn, SuggestionView, ask_title, input_summary, needs_label, place_line, session_suggestion, tool_request,
};
use crate::palette::Palette;
pub(super) use crate::ui::permission_cards::*;
#[cfg(test)]
pub(super) use nexus_desktop_code_view::permission_queue::PermissionQueue;

impl Workspace {
    pub(super) fn toggle_permission_group(
        &mut self,
        review: bool,
        small: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let View::Code(view) = &mut self.view else { return };
        let queue = &mut view.dock.permissions;
        let closed_review = queue.reviewing;
        if closed_review {
            queue.reviewing = false;
        } else if review {
            queue.collapsed = false;
            let first = queue
                .pending(&view.blocks)
                .first()
                .and_then(|block| tool_request(block));
            queue.select(first.map(str::to_owned));
            queue.reviewing = small;
            queue.scroll.set_offset(point(px(0.), px(0.)));
        } else {
            queue.collapsed = !queue.collapsed;
        }
        view.dock.menu = None;
        view.dock.permissions.keep_focus = true;
        view.dock.keys.card.focus(window, cx);
        if closed_review {
            self.dock_request_changed(cx);
        }
        cx.notify();
    }

    pub(super) fn toggle_permission(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        if !view.blocks.iter().any(|block| tool_request(block) == Some(id.as_str())) {
            return;
        }
        view.dock.permissions.keep_focus = true;
        view.dock.keys.card.focus(window, cx);
        let queue = &mut view.dock.permissions;
        queue.select((queue.open() != Some(&id)).then_some(id));
        view.dock.menu = None;
        view.dock.reason.update(cx, |state, cx| state.set_value("", window, cx));
        let pending = view.dock.permissions.current(&view.blocks);
        view.dock.follow(pending, cx);
        self.dock_request_changed(cx);
        cx.notify();
    }

    /// Allow always… opens the open request's rules, or closes them. They come after its long command, under the
    /// tray's fold, so the tray scrolls until they show.
    fn toggle_rules(&mut self, cx: &mut Context<Self>) {
        self.toggle_dock_menu(Menu::Always, cx);
        let View::Code(view) = &self.view else { return };
        let queue = &view.dock.permissions;
        if view.dock.menu == Some(Menu::Always)
            && let Some(ix) = queue
                .pending(&view.blocks)
                .iter()
                .position(|block| tool_request(block) == queue.open())
        {
            queue.scroll.scroll_to_item(ix + 1);
        }
    }

    /// Where the open session runs, for the card's location line.
    fn approval_place(&self, thread: &str) -> RunsOn {
        let machines = crate::machines::get();
        match machines.machine_of(thread) {
            None => RunsOn::Here,
            Some(machine) if machines.is_cloud(&machine) => RunsOn::Cloud,
            Some(machine) => machines
                .servers()
                .into_iter()
                .find(|server| server.id == machine)
                .map_or(RunsOn::Here, |server| RunsOn::Server(server.name.clone())),
        }
    }

    /// "Deny with a reason…": the reason field shows under the open request and takes the keys; Enter in it denies.
    pub(super) fn open_deny_reason(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        view.dock.permissions.noting = true;
        view.dock.permissions.keep_focus = true;
        view.dock.menu = None;
        let reason = view.dock.reason.clone();
        reason.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// The reason field closes, empty, and the keys go back to the card.
    pub(super) fn close_deny_reason(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else { return };
        view.dock.permissions.noting = false;
        let (reason, card) = (view.dock.reason.clone(), view.dock.keys.card.clone());
        reason.update(cx, |state, cx| state.set_value("", window, cx));
        window.focus(&card, cx);
        cx.notify();
    }

    pub(super) fn allow_visible_request(&self, id: &str, cx: &mut Context<Self>) -> bool {
        let View::Code(view) = &self.view else { return false };
        if self.org_scope.active_board().is_some() {
            return false;
        }
        let visible = view.dock.permissions.reveal_before_allow(id);
        if !visible {
            cx.notify();
        }
        visible
    }

    pub(super) fn answer_tool_request(
        &mut self,
        id: String,
        decision: Decision,
        suggestion: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.answer_tool_request_with_message(id, decision, suggestion, None, cx);
    }

    pub(super) fn answer_tool_request_with_message(
        &mut self,
        id: String,
        decision: Decision,
        suggestion: Option<usize>,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.send_answer(id, decision, suggestion, message, None, cx);
    }

    /// Answer request `id` of the open session (a tool request, question or plan), once: the queue tracks the answer
    /// until it lands, and drops the request when the agent no longer waits on it.
    pub(super) fn send_answer(
        &mut self,
        id: String,
        decision: Decision,
        suggestion: Option<usize>,
        message: Option<String>,
        answers: Option<serde_json::Map<String, serde_json::Value>>,
        cx: &mut Context<Self>,
    ) {
        let View::Code(view) = &self.view else { return };
        let thread = view.id.clone();
        let Some(runs) = self.runs(&thread) else { return };
        let View::Code(view) = &mut self.view else { return };
        if !view.dock.permissions.begin(&view.blocks, &id) {
            return;
        }
        view.dock.menu = None;
        let result = runs.approve_request(thread.clone(), id.clone(), decision, message, suggestion, answers);
        cx.spawn(async move |this, cx| {
            let result = result
                .await
                .unwrap_or_else(|_| Err("The session runner stopped.".into()))
                .map(|_| ());
            let _ = this.update(cx, |this, cx| {
                if let View::Code(view) = &mut this.view
                    && view.id == thread
                {
                    view.dock.permissions.finish(id, result);
                    view.dock.permissions.follow(&view.blocks);
                    let pending = view.dock.permissions.current(&view.blocks);
                    view.dock.follow(pending, cx);
                    this.dock_request_changed(cx);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// What a click on a request does.
    fn request_act(&mut self, id: &str, act: RequestAct, window: &mut Window, cx: &mut Context<Self>) {
        let id = id.to_owned();
        match act {
            RequestAct::Toggle => self.toggle_permission(id, window, cx),
            RequestAct::Allow => {
                if self.allow_visible_request(&id, cx) {
                    self.answer_tool_request(id, Decision::Allow, None, cx);
                }
            }
            RequestAct::AllowSession => {
                if !self.allow_visible_request(&id, cx) {
                    return;
                }
                let View::Code(view) = &self.view else { return };
                let rule = view.blocks.iter().find_map(|block| match block {
                    Block::Approval {
                        request_id,
                        suggestions,
                        ..
                    } if *request_id == id => session_suggestion(suggestions),
                    _ => None,
                });
                self.answer_tool_request(id, Decision::AllowSession, rule, cx);
            }
            RequestAct::Deny => {
                let simple = self.simple_approvals();
                let message = if !simple
                    && let View::Code(view) = &mut self.view
                    && view.dock.permissions.notes_request(&id)
                {
                    let message = view.dock.reason.read(cx).value().trim().to_string();
                    view.dock.reason.update(cx, |state, cx| state.set_value("", window, cx));
                    Some(message).filter(|message| !message.is_empty())
                } else {
                    None
                };
                self.answer_tool_request_with_message(id, Decision::Deny, None, message, cx);
            }
            RequestAct::QuickAllow => self.emit_code_view(CodeViewEvent::Approve { request: id }, cx),
            RequestAct::QuickDeny => self.emit_code_view(CodeViewEvent::Deny { request: id }, cx),
            RequestAct::Rules => self.toggle_rules(cx),
            RequestAct::Reason => self.open_deny_reason(window, cx),
        }
    }

    /// Whether the open session's agent takes only a plain yes or no.
    fn simple_approvals(&self) -> bool {
        let View::Code(view) = &self.view else { return false };
        self.code_session()
            .map(|session| session.agent)
            .or_else(|| {
                nexus_workbench::local_acp::is_custom_thread_id(&view.id)
                    .then_some(nexus_workbench::event::SessionAgent::Acp)
            })
            .is_some_and(|agent| harness(agent).session_features().uses_simple_approvals)
    }

    pub(super) fn render_permission_queue(
        &self,
        view: &CodeView,
        palette: Palette,
        limit: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let queue = &view.dock.permissions;
        let pending = queue.pending(&view.blocks);
        if pending.is_empty() {
            return None;
        }
        let label = needs_label(&pending);
        let compact = !permission::fits(queue, limit);
        let agent = self.code_session().map(|session| session.agent);
        let simple = self.simple_approvals();
        let agent_label = self.code_session().map_or("The agent", |session| {
            super::session_peek::session_agent_label(session, super::code_title::code_meter::agent_name)
        });
        let this = cx.weak_entity();
        // A click after the window closed has nothing left to answer.
        let on: OnRequest = Rc::new(move |id, act, window, cx| {
            this.update(cx, |this, cx| this.request_act(id, act, window, cx)).ok();
        });
        let mut footer = None;
        let mut selected_row = None;
        let mut rows = Vec::new();
        for block in pending {
            let Block::Approval {
                request_id,
                tool,
                input,
                description,
                suggestions,
                ..
            } = block
            else {
                unreachable!()
            };
            let busy = queue.is_busy(request_id);
            let rules = if simple { Vec::new() } else { describe_all(suggestions) };
            let open = (queue.open() == Some(request_id)).then(|| OpenRequest {
                mark: match agent {
                    Some(agent) => super::model_menu::maker_mark(super::new_code::agent_maker(agent), 14., palette),
                    None => glyph(super::code_view::tool_icon(tool), palette.icon).into_any_element(),
                },
                title: ask_title(agent_label, tool),
                error: queue.error(request_id).map(String::as_str),
                rules: !rules.is_empty(),
                reasons: !simple,
                reason: (!simple && queue.noting).then_some(&view.dock.reason),
                allow: &view.dock.keys.allow,
                place: place_line(&self.approval_place(&view.id)),
            });
            let ruling = open.is_some() && !simple && view.dock.menu == Some(Menu::Always);
            let summary = input_summary(agent, tool, input);
            let cwd = match nexus_workbench::tool_rows::request_folder(input) {
                nexus_workbench::tool_rows::RequestFolder::Reported(folder) => Some(folder.to_owned()),
                nexus_workbench::tool_rows::RequestFolder::Absent => Some(self.agents_folder_label(cx)),
                nexus_workbench::tool_rows::RequestFolder::Uncertain => None,
            };
            let request = Request {
                id: request_id,
                agent,
                tool,
                summary: &summary,
                description: description.as_deref(),
                input,
                cwd,
                busy,
                choices: Choices {
                    allow: true,
                    session: !simple && session_suggestion(suggestions).is_some(),
                    deny: true,
                },
                open,
            };
            if request.open.is_some() {
                selected_row = Some(rows.len());
            }
            let (row, answers) = permission::request_row(request, &on, palette);
            rows.push(row);
            footer = footer.or(answers);
            if ruling {
                // The rules are the body's next child, so opening them scrolls them into view (`toggle_rules`).
                rows.push(render_rules(request_id, rules, busy, palette, cx));
            }
        }
        let this = cx.weak_entity();
        let on: OnTray = Rc::new(move |act, window, cx| {
            let review = compact || act == TrayAct::Review;
            this.update(cx, |this, cx| this.toggle_permission_group(review, compact, window, cx))
                .ok();
        });
        let tray = Tray {
            queue,
            label,
            limit,
            rows,
            selected_row,
            footer,
            focus: &view.dock.keys.card,
        };
        Some(permission::tray(tray, &on, palette))
    }
}

/// The rules behind "Allow always…": each says what it allows and where, with its button.
fn render_rules(
    request_id: &str,
    rules: Vec<SuggestionView>,
    busy: bool,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let mut list = v_flex().w_full().gap(px(6.));
    for rule in rules {
        let id = request_id.to_owned();
        let title = match rule.code {
            Some(code) => format!("{} {code}", rule.title),
            None => rule.title,
        };
        list = list.child(remember_rule(
            title,
            rule.scope,
            answer_button(
                SharedString::from(format!("permission-rule-{request_id}-{}", rule.index)),
                "Allow and remember",
                false,
                !busy,
                palette,
            )
            .rounded_full()
            .debug_selector({
                let selector = format!("permission-rule-{request_id}-{}", rule.index);
                move || selector
            })
            .when(!busy, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| {
                    this.answer_tool_request(id.clone(), Decision::AllowSession, Some(rule.index), cx);
                }))
            }),
            palette,
        ));
    }
    list.into_any_element()
}

#[cfg(test)]
mod view_tests;
