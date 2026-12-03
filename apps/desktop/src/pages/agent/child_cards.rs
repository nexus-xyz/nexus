//! The Assistant thread's child cards (ASSISTANT.md, "Child cards"): one card per session the conversation started,
//! stacked above the thread. Header (title, repository, agent and model), payer, state, one line, and Open, Tell it…
//! and Stop. A child that rests or ended collapses to its outcome with Open. The rules and the strict read are
//! `nexus_desktop_core::agent_children`'s; Nexus UI draws the same cards (`agent-child-cards.tsx`).
//!
//! The list is `GET /v1/agents/conversations/{id}/children`, read when the conversation opens and after each answer,
//! and again every [`POLL`] (`wakeups::pace`) while a child works or waits. A failed read keeps the cards. A card
//! update is not a reply: nothing here writes into the thread. Leaving the conversation drops its cards.

use std::time::Duration;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_core::agent_children::{self as kids, Child};
use serde_json::Value;

use super::{AgentPage, card, meta, open_link};
use crate::pages::{Verb, fetch, org_url, ui};
use crate::palette::Palette;

const POLL: Duration = Duration::from_secs(5);

/// The conversation's children, the Tell it… box that is open, and the poll's timer.
#[derive(Default)]
pub struct ChildCards {
    list: Vec<Child>,
    /// The child whose Tell it… box is open, and the box.
    telling: Option<(String, Entity<InputState>)>,
    /// The last Stop or Tell it… did not go through.
    problem: bool,
    poll: Option<Task<()>>,
}

impl ChildCards {
    /// The children as they are now, for the view tests.
    #[cfg(test)]
    pub fn list(&self) -> &[Child] {
        &self.list
    }
}

impl AgentPage {
    /// The children as they are now, for the view tests.
    #[cfg(test)]
    pub fn child_list(&self) -> &[Child] {
        self.children.list()
    }

    /// Reads the conversation's children, and schedules the next read while one works or waits.
    pub fn read_children(&mut self, cx: &mut Context<Self>) {
        let conversation = self.pane.conversation.clone();
        let Some(path) = conversation.as_deref().and_then(kids::children_path) else {
            self.children = ChildCards::default();
            return;
        };
        fetch(
            cx,
            self.ctx.gateway.request(Verb::Get, path, None),
            move |this, answer, cx| {
                // An answer for a conversation the page has left changes nothing.
                if this.pane.conversation != conversation {
                    return;
                }
                if let Some(list) = answer.ok().and_then(|body| kids::children_of(&body)) {
                    this.children.list = list;
                }
                this.children.poll = this.children.list.iter().any(Child::open).then(|| {
                    cx.spawn(async move |this, cx| {
                        let wait = crate::wakeups::pace(POLL, cx);
                        cx.background_executor().timer(wait).await;
                        this.update(cx, |this, cx| this.read_children(cx)).ok();
                    })
                });
            },
        );
    }

    /// Stop or Tell it… reaches Gateway as the person; the list reads again when it lands.
    fn child_call(&mut self, path: String, body: Option<Value>, cx: &mut Context<Self>) {
        self.children.problem = false;
        let conversation = self.pane.conversation.clone();
        fetch(
            cx,
            self.ctx.gateway.request(Verb::Post, path, body),
            move |this, answer, cx| {
                // The page moved to another conversation: its cards are not the ones acted on.
                if this.pane.conversation != conversation {
                    return;
                }
                if answer.is_ok() {
                    this.read_children(cx);
                } else {
                    this.children.problem = true;
                }
            },
        );
    }

    pub fn stop_child(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(path) = kids::stop_path(id) {
            self.child_call(path, None, cx);
        }
    }

    /// Opens the Tell it… box of `id`, or closes it when it is open.
    fn toggle_tell(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.children.telling.as_ref().is_some_and(|(open, _)| open == id) {
            self.children.telling = None;
        } else {
            let input = cx.new(|cx| InputState::new(window, cx));
            self.children.telling = Some((id.to_string(), input));
        }
        cx.notify();
    }

    fn send_tell(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, input)) = self.children.telling.as_ref() else {
            return;
        };
        let text = input.read(cx).value().to_string();
        if let Some((path, body)) = kids::tell(id, &text) {
            input.update(cx, |state, cx| state.set_value("", window, cx));
            self.children.telling = None;
            self.child_call(path, Some(body), cx);
        }
    }

    /// The strip above the thread; nothing when the conversation started no session.
    pub(super) fn child_strip(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.children.list.is_empty() {
            return None;
        }
        let cards = self
            .children
            .list
            .iter()
            .enumerate()
            .map(|(ix, child)| self.child_card(ix, child, palette, cx));
        Some(
            v_flex().w_full().gap(px(8.)).children(cards).children(
                self.children
                    .problem
                    .then(|| ui::note("That did not go through. Try again.", palette)),
            ),
        )
    }

    fn child_card(&self, ix: usize, child: &Child, palette: Palette, cx: &mut Context<Self>) -> Div {
        let url = org_url(
            &self.ctx.gateway.site_url(),
            &self.ctx.org,
            &format!("/sessions/cloud/{}", child.id),
        );
        let open = ui::button(("child-open", ix), "Open", palette).on_click(move |_, _, cx| open_link(&url, cx));
        let line = child.line();
        if !child.open() {
            // Collapsed: the outcome, and Open.
            return card(palette).child(
                h_flex()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(13.))
                            .text_color(palette.foreground)
                            .child(child.title.clone()),
                    )
                    .child(meta(
                        if line == child.word() {
                            line
                        } else {
                            format!("{} · {line}", child.word())
                        },
                        palette,
                    ))
                    .child(open),
            );
        }
        let id = child.id.clone();
        let mut actions = h_flex().gap(px(8.)).child(open);
        if child.can_tell() {
            let tell_id = id.clone();
            actions = actions.child(
                ui::button(("child-tell", ix), "Tell it…", palette)
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle_tell(&tell_id, window, cx))),
            );
        }
        if child.can_stop() {
            let stop_id = id.clone();
            actions = actions.child(
                ui::button(("child-stop", ix), "Stop", palette)
                    .on_click(cx.listener(move |this, _, _, cx| this.stop_child(&stop_id, cx))),
            );
        }
        let telling = self
            .children
            .telling
            .as_ref()
            .filter(|(open, _)| *open == id)
            .map(|(_, input)| input.clone());
        card(palette)
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(palette.foreground)
                    .child(child.title.clone()),
            )
            .child(meta(
                [child.repo.clone(), Some(child.who())]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · "),
                palette,
            ))
            .child(meta(kids::payer_line(&child.payer).to_string(), palette))
            .child(meta(
                if line == child.word() {
                    line
                } else {
                    format!("{} · {line}", child.word())
                },
                palette,
            ))
            .child(actions)
            .children(telling.map(|input| {
                let send_id = id.clone();
                h_flex()
                    .gap(px(8.))
                    .child(div().flex_1().child(gpui_kit::component::input::Input::new(&input)))
                    .child(
                        ui::button(("child-send", ix), "Send", palette)
                            .on_click(cx.listener(move |this, _, window, cx| this.send_tell(&send_id, window, cx))),
                    )
            }))
    }
}
