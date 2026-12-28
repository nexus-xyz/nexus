//! An open Code session on the page, laid out as Desktop's session page: the transcript, and under it the dock. The
//! dock says how the machine is, holds the permissions the agent asks for over the composer, and gives the composer's
//! place to a question or a plan.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::agent_questions::{PLAN_TOOL, plan_of, questions_of};
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::marks::maker_mark;
use nexus_desktop_transcript::prompts::permission::{
    self, OnRequest, OnTray, OpenRequest, Request, RequestAct, Tray, TrayAct,
};
use nexus_desktop_transcript::prompts::plan::{OnPlan, PlanAct, PlanCard, plan_card};
use nexus_desktop_transcript::prompts::question::{OnQuestion, QuestionAct, QuestionCard, question_card};
use nexus_desktop_transcript::prompts::words::{RunsOn, ask_title, needs_label, place_line};
use nexus_desktop_transcript::todo_bar::todo_bar;
use nexus_desktop_ui::composer_parts::{HALO_WIDTH, halo_room};
use nexus_desktop_ui::foot_fade;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::message_text::MessageText;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::prose::prose;
use nexus_desktop_ui::{external_link, frost, motion, tokens};
use nexus_session_types::tool_rows::{RequestFolder, request_folder};
use serde_json::Value;

use super::CodeSession;
use super::log::collapsed_approval_summary;
use crate::chat::column;

/// Desktop's words while a session's machine comes up (`nexus-desktop-sessions/src/cloud/words.rs`).
const STARTING: &str = "Starting a machine";
/// The server says that the machine does not answer. It says the same of one that sleeps.
const UNREACHABLE: &str = "Can’t reach this session’s machine. It may be asleep.";
/// What takes the composer's place once the session is over.
const ENDED: &str = "This session ended. Start a new one to go on.";
/// Where a tool runs when its request names no folder. Desktop's words.
const FOLDER: &str = "Project folder on the session’s machine";
/// The room under the dock.
const FOOT: f32 = 28.;
/// The room around the permissions while they cover the page.
const REVIEW_INSET: f32 = 12.;

impl CodeSession {
    /// The session, with `composer` in its dock.
    pub fn page(
        &mut self,
        composer: AnyElement,
        gutter: Pixels,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.settle_dock(window, cx);
        let transcript = self.transcript(gutter, palette, cx);
        let dock = self.render_dock(composer, gutter, palette, cx);
        let reviewing = self.dock.permissions.reviewing;
        v_flex()
            .relative()
            .size_full()
            .min_h(px(0.))
            .child(self.dock.pane.measure(cx))
            .child(transcript)
            .child(dock)
            .when(reviewing, |page| {
                let limit = self.dock.pane.height() - REVIEW_INSET * 2.;
                page.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(frost::cover(&palette))
                        .p(px(REVIEW_INSET))
                        .children(self.render_permissions(limit, palette, cx)),
                )
            })
            .into_any_element()
    }

    fn render_dock(
        &mut self,
        composer: AnyElement,
        gutter: Pixels,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let notice = self.render_machine(palette, cx);
        if notice.is_none() {
            self.dock.layout.clear_notices();
        }
        let notice = notice.map(|notice| {
            let measure = self.dock.layout.measure_notices(cx);
            div().relative().w_full().child(measure).child(notice)
        });
        // A question or a plan comes before the permissions, as on Desktop.
        let card = self.render_card(palette, cx);
        let queue = &self.dock.permissions;
        let permissions = card.is_none() && !queue.reviewing && !queue.pending(&self.asks.blocks).is_empty();
        let groups = usize::from(permissions);
        let limit = self.dock.layout.budget(&self.dock.pane, groups);
        let primary = if card.is_some() {
            self.dock.layout.card_limit(&self.dock.pane, groups)
        } else {
            self.dock.layout.primary_limit(&self.dock.pane, groups)
        };
        let main = div()
            .relative()
            .child(self.dock.layout.measure_composer(cx))
            .child(match card {
                Some(card) => card,
                None if self.ended => render_ended(palette),
                None => v_flex()
                    .w_full()
                    .gap(px(8.))
                    .children(self.render_plan_bar(palette, cx))
                    .child(composer)
                    .into_any_element(),
            });
        let place = div().id("code-dock").min_h(px(0.));
        // A scroll box cuts the composer's soft shadow, so the dock is one only while it must scroll.
        let place = if self.dock.layout.scrolls_over(primary) {
            halo_room(place.max_h(px(primary + 2. * HALO_WIDTH)).overflow_y_scroll())
        } else {
            place
        };
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .child(foot_fade::mark(foot_fade::foot(&frost::Look::now(&palette), false)))
            .child(
                column(gutter).pb(px(FOOT)).child(
                    v_flex()
                        .w_full()
                        .gap(px(8.))
                        .children(notice)
                        .when(permissions, |dock| {
                            dock.children(self.render_permissions(limit, palette, cx))
                        })
                        .child(place.child(main)),
                ),
            )
    }

    /// The machine is on its way, or does not answer.
    fn render_machine(&self, palette: Palette, cx: &App) -> Option<AnyElement> {
        if self.starting {
            let dot = div().size(px(7.)).rounded_full().bg(palette.foreground).with_animation(
                "start-dot",
                Animation::new(motion::PULSE)
                    .repeat()
                    .with_max_fps(motion::LOOP_FPS)
                    .with_easing(pulsating_between(0.3, 1.0)),
                |dot, delta| dot.opacity(delta),
            );
            return Some(
                h_flex()
                    .debug_selector(|| "machine-starting".into())
                    .w_full()
                    .gap(px(8.))
                    .px(px(4.))
                    .text_sm()
                    .text_color(palette.muted)
                    .child(dot)
                    .child(tr(STARTING))
                    .into_any_element(),
            );
        }
        (self.chat.read(cx).is_unreachable() && !self.ended).then(|| {
            note(Lucide::Moon, UNREACHABLE, palette)
                .debug_selector(|| "machine-unreachable".into())
                .into_any_element()
        })
    }

    /// The agent's to-do list, over the composer.
    fn render_plan_bar(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let todos = self.log.blocks.iter().find_map(|block| match block {
            Block::Plan(todos) => Some(todos.as_slice()),
            _ => None,
        })?;
        let toggle = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.dock.todos_open = !this.dock.todos_open;
            cx.notify();
        });
        Some(todo_bar(todos, self.dock.todos_open, palette, toggle).into_any_element())
    }

    /// The question or the plan that has the composer's place.
    fn render_card(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.asks_in_composer() {
            return None;
        }
        let Some(Block::Approval {
            request_id,
            tool,
            input,
            ..
        }) = self.dock.permissions.current(&self.asks.blocks)
        else {
            return None;
        };
        let problem = match &self.dock.problem {
            Some(problem) => div()
                .text_size(px(13.))
                .text_color(palette.destructive)
                .child(MessageText::new("card-problem", problem.clone()))
                .into_any_element(),
            None => div().into_any_element(),
        };
        if tool == PLAN_TOOL {
            return self.render_plan(request_id, input, problem, palette, cx);
        }
        let questions = questions_of(input);
        let card = QuestionCard {
            name: self.agent.short_label(),
            questions: &questions,
            values: &self.values(&questions, cx),
            draft: &self.dock.question,
            others: &self.dock.others(),
            waits: input.get("isBlocking").and_then(Value::as_bool) != Some(false),
            focus: &self.dock.keys.card,
            problem,
            room: self.dock.layout.card_limit(&self.dock.pane, 0),
        };
        let this = cx.weak_entity();
        let on: OnQuestion = Rc::new(move |act: QuestionAct, window, cx| {
            // The session closed under the click: there is nothing left to answer.
            this.update(cx, |this, cx| this.question_act(act, window, cx)).ok();
        });
        Some(question_card(card, &on, palette))
    }

    fn render_plan(
        &self,
        request: &str,
        input: &Value,
        problem: AnyElement,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let body = self
            .dock
            .plan
            .as_ref()
            .map(|(_, body)| prose(external_link::text_view(body).selectable(true), palette).into_any_element());
        let card = PlanCard {
            request,
            name: self.agent.short_label(),
            plan: plan_of(input),
            body,
            change: &self.dock.fields.as_ref()?.change,
            canon: false,
            // The browser starts no Code session yet.
            elsewhere: false,
            problem,
            room: self.dock.layout.card_limit(&self.dock.pane, 0),
        };
        let this = cx.weak_entity();
        let on: OnPlan = Rc::new(move |act: PlanAct, _, cx| {
            // As for a question.
            this.update(cx, |this, cx| this.plan_act(act, cx)).ok();
        });
        Some(plan_card(card, &on, palette))
    }

    /// The tray of permissions the agent waits for. Only the answers the agent takes show.
    fn render_permissions(&self, limit: f32, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let queue = &self.dock.permissions;
        let pending = queue.pending(&self.asks.blocks);
        if pending.is_empty() {
            return None;
        }
        let label = needs_label(&pending);
        let small = !permission::fits(queue, limit);
        let this = cx.weak_entity();
        // As for a question.
        let on: OnRequest = Rc::new(move |id: &str, act: RequestAct, window, cx| {
            this.update(cx, |this, cx| this.request_act(id, act, window, cx)).ok();
        });
        let reason = self.dock.fields.as_ref().map(|fields| &fields.reason);
        let mut footer = None;
        let mut rows = Vec::new();
        for ask in pending {
            let Block::Approval {
                request_id,
                tool,
                summary,
                input,
                description,
                ..
            } = ask
            else {
                continue;
            };
            let open = (queue.open.as_ref() == Some(request_id)).then(|| OpenRequest {
                mark: maker_mark(self.agent.maker(), 14., palette),
                title: ask_title(self.agent.label(), tool),
                error: queue.error(request_id).map(String::as_str),
                rules: false,
                reasons: true,
                reason: reason.filter(|_| queue.noting),
                allow: &self.dock.keys.allow,
                place: place_line(&RunsOn::Cloud),
            });
            let agent = Some(self.agent);
            let summary = collapsed_approval_summary(self.agent, tool, input, summary);
            let cwd = match request_folder(input) {
                RequestFolder::Reported(folder) => Some(folder.to_owned()),
                RequestFolder::Absent => Some(tr(FOLDER).to_string()),
                RequestFolder::Uncertain => None,
            };
            let request = Request {
                id: request_id,
                agent,
                tool,
                summary: &summary,
                description: description.as_deref(),
                input,
                review: Default::default(),
                cwd,
                busy: queue.is_busy(request_id),
                choices: self.asks.choices(request_id),
                open,
            };
            let (row, answers) = permission::request_row(request, &on, palette);
            rows.push(row);
            footer = footer.or(answers);
        }
        let this = cx.weak_entity();
        let on: OnTray = Rc::new(move |act: TrayAct, window, cx| {
            // As for a question.
            this.update(cx, |this, cx| this.tray_act(act, small, window, cx)).ok();
        });
        let tray = Tray {
            queue,
            label,
            limit,
            rows,
            footer,
            focus: &self.dock.keys.card,
        };
        Some(permission::tray(tray, &on, palette))
    }
}

/// The composer's place in a session that is over.
fn render_ended(palette: Palette) -> AnyElement {
    note(Lucide::Square, ENDED, palette)
        .debug_selector(|| "session-ended".into())
        .into_any_element()
}

/// A line of its own in the dock.
fn note(icon: Lucide, text: &'static str, palette: Palette) -> Div {
    h_flex()
        .w_full()
        .gap(px(8.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(tokens::radius::CARD))
        .border_1()
        .border_color(palette.border)
        .bg(palette.raised)
        .text_size(px(13.))
        .text_color(palette.muted)
        .child(Icon::new(icon).size(px(14.)).text_color(palette.icon))
        .child(div().flex_1().min_w(px(0.)).child(tr(text)))
}
