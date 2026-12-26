//! What a Code session shows under its transcript while it runs here, as the Nexus app's session dock
//! (`session.tsx`):
//!
//! - A request for a secret (`request_secret`, `secret-request-card.tsx`), first: `secret_card.rs`.
//! - A question from the agent (`AskUserQuestion`, `question.tsx`): its options, one or many, and an answer of your
//!   own. Submit answer sends them; Skip tells the agent you skipped it.
//! - A plan it wants to start on (`ExitPlanMode`): the plan and the canon's four answers (`PLAN_ANSWERS`): three yeses
//!   that approve it and set the session's mode, and No, keep planning, with what to change. Implement in a new session
//!   stays as a fifth, quieter answer.
//! - Any other request to use a tool (`permission_queue.rs`): Allow, Allow for this session, Deny; the agent's rules
//!   behind Allow always…, and a reason behind Deny with a reason….
//! - Tool requests form an expandable queue above the composer. Each decision targets one request.
//! - Otherwise the composer, with the messages queued behind the running turn above it (`queued-chips.tsx`), and the
//!   session's model, effort and permission mode as chips in its toolbar (`effort-menu.tsx`).

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::api::UpdateArgs;
use nexus_workbench::event::{Decision, Effort, LimitStop, PermissionMode, SessionAgent};
use nexus_workbench::limit_stop;
use serde_json::{Map, Value};

use super::code_view::CodeView;
use super::queue_drag::{QueuedDrag, grip};
use super::queued_edit::WaitingPlace;
use super::{View, Workspace, transcript};
#[cfg(test)]
use crate::agents::modes::{MODES, mode_words};
use crate::code::{Block, CodeSession};
use crate::i18n::tr;
use crate::motion;
use crate::palette::Palette;
pub(super) use crate::ui::buttons::small_icon_button as icon_button;
pub(super) use crate::ui::menu::menu_layer;
use crate::ui::tooltip::Tip as _;

pub(super) use crate::agents::agent_name;

pub(super) fn code_model_chip_label(
    session: &CodeSession,
    picked: Option<&str>,
    waiting: bool,
    ran: Option<&str>,
    catalog: &[nexus_workbench::agent_models::Model],
) -> String {
    let agent_label = || super::session_peek::session_agent_label(session, nexus_workbench::driver::label).to_owned();
    // A custom agent chooses its own model: the chip names the agent.
    if session.agent == SessionAgent::Acp {
        return agent_label();
    }
    chip_model_label(catalog, picked, waiting, ran).unwrap_or_else(agent_label)
}
pub(super) use crate::models::agent_questions::{
    PLAN_TOOL, QUESTION_TOOL, Question, plan_of, question_answers, question_receipt, questions_of,
};
pub(super) use crate::models::permission_rules::describe_all;
pub(super) use crate::ui::card_buttons::{answer_button, card, card_head, text_button};
#[cfg(test)]
use crate::ui::dock_pieces::QUEUE_LINE;
use crate::ui::dock_pieces::{QUEUE_OPEN_EXTRA, held_header, queue_actions, queue_opens};
pub(super) use crate::ui::dock_pieces::{action_button, queue_line};

pub(super) use crate::models::effort::{self, EFFORTS};
pub(super) use nexus_desktop_code_view::dock::{Dock, Menu, QUESTIONS, QueueRow};
pub(super) use nexus_desktop_code_view::dock_parts::{
    ON_QUEUE_CAP, ON_QUEUE_LINE, chip_model_label, fast_hint, interrupt_title, last_turn_model, mode_note,
    mode_restart_hint, next_prompt_mode, on_queue_row, on_queue_words, todo_bar, todo_row,
};
#[cfg(test)]
pub(super) use nexus_desktop_code_view::dock_parts::{mode_chip_names, mode_tip_with_shift_tab, unavailable_mode_hint};
pub(super) use nexus_desktop_composer::marks::chip;
use nexus_desktop_composer::marks::{ModelChipLook, model_chip_with_mark};
use nexus_desktop_transcript::prompts::plan::{OnPlan, PlanAct, PlanCard, plan_card};
use nexus_desktop_transcript::prompts::question::{
    OnQuestion, QuestionAct, QuestionCard, QuestionDraft, SKIPPED, question_card,
};
use nexus_desktop_transcript::prompts::words::special_tool;

/// A queue row's tooltip while its message waits for the session's machine. The row itself reads as any "On queue"
/// row: the message waits behind another, which is what the person needs to see.
fn waits_tooltip(window: &mut Window, cx: &mut App) -> AnyView {
    gpui_kit::component::tooltip::Tooltip::new(tr(super::cloud_outgoing::NOT_READ_YET)).build(window, cx)
}

/// The dock for an opened session: its fields, and what the window does when they change.
pub(super) fn new_dock(window: &mut Window, cx: &mut Context<Workspace>) -> Dock {
    let reason =
        cx.new(|cx| InputState::new(window, cx).placeholder(tr("Tell the agent what to do instead (optional)")));
    let change = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Tell the agent what to change (optional)")));
    let others: Vec<_> = (0..QUESTIONS)
        .map(|_| cx.new(|cx| InputState::new(window, cx).placeholder(tr("Write your answer…"))))
        .collect();
    let mut subscriptions = vec![
        cx.subscribe_in(&reason, window, |this, _, event: &InputEvent, window, cx| {
            // Enter in the reason denies, but not in the moment after the card appears (`approval_keys.rs`).
            if let InputEvent::PressEnter { shift: false, .. } = event
                && !this.approval_arming()
            {
                this.deny_with_reason(window, cx);
            }
        }),
        cx.subscribe_in(&change, window, |this, state, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event
                && !state.read(cx).value().trim().is_empty()
            {
                this.keep_planning(window, cx);
            }
        }),
    ];
    let (secret, typed) = super::secret_card::new_card(window, cx);
    subscriptions.push(typed);
    for (ix, other) in others.iter().enumerate() {
        subscriptions.push(cx.subscribe_in(
            other,
            window,
            move |this, _, event: &InputEvent, window, cx| match event {
                // Typing an answer of your own picks it.
                InputEvent::Change => this.pick_custom(ix, true, cx),
                // Enter goes on: to the next question, or from the last one it submits.
                InputEvent::PressEnter { shift: false, .. } => this.question_enter(window, cx),
                _ => {}
            },
        ));
    }
    Dock::new(
        reason,
        change,
        others,
        secret,
        super::approval_keys::ApprovalKeys::new(cx),
        subscriptions,
    )
}

impl Workspace {
    /// The dock's request may have changed: a new question's fields are cleared and a card takes the keys, after this
    /// update. The transcript landing, a request answered or opened, a question's step, the runner arriving and a
    /// secret request opening or closing call it.
    pub(super) fn dock_request_changed(&self, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let window = self.window_handle;
        cx.defer(move |cx| {
            let settled = window.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.prepare_question_fields(window, cx);
                    this.focus_approval(window, cx);
                })
            });
            if let Err(error) = settled.and_then(|settled| settled) {
                eprintln!("nexus-desktop-gpui: dock focus: {error}");
            }
        });
    }

    /// A Board or a different session can replace the dock between the request and the focus callback.
    pub(super) fn defer_dock_focus(target: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        let host = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let Some(host) = host.upgrade() else { return };
            let workspace = host.read(cx);
            if workspace.org_scope.active_board().is_none()
                && let View::Code(view) = &workspace.view
                && (target == view.dock.keys.card || target == view.dock.keys.allow)
            {
                window.focus(&target, cx);
            }
        });
    }

    /// Clear before unmasking a reused field, so a previous private answer never flashes in another question.
    pub(super) fn prepare_question_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, request, tool, input)) = self.pending_request() else {
            return;
        };
        if tool.as_deref() != Some(QUESTION_TOOL) {
            return;
        }
        let visible = self.org_scope.active_board().is_none();
        let Some(dock) = self.dock_mut() else { return };
        if visible && std::mem::take(&mut dock.refocus) {
            let card = dock.keys.card.clone();
            Self::defer_dock_focus(card, window, cx);
        }
        if dock.questions_for.as_deref() == Some(&request) {
            return;
        }
        dock.questions_for = Some(request);
        let others = dock.others.clone();
        let questions = questions_of(&input);
        for (ix, other) in others.into_iter().enumerate() {
            let secret = questions.get(ix).is_some_and(|question| question.secret);
            other.update(cx, |state, cx| {
                state.set_value("", window, cx);
                state.set_masked(secret, window, cx);
            });
        }
    }

    /// The open Code session's summary.
    pub(super) fn code_session(&self) -> Option<&CodeSession> {
        let View::Code(view) = &self.view else {
            return None;
        };
        let told = || self.code_state.told.as_ref().filter(|told| told.id == view.id);
        self.session_by_id(&view.id).or_else(told)
    }

    /// Keeps what the server tells of the open cloud session while its machine is not read, so its model, effort and
    /// mode show and change while it sleeps, as for one that was read before it fell asleep. None from a server that
    /// does not say how the agent works, and until the session's id on its machine is known.
    pub(super) fn read_told_session(&mut self) {
        let told = match &self.view {
            View::Code(view) => self
                .cloud_machine_of_session(&view.id)
                .filter(|machine| {
                    self.machine_thread(machine) == Some(view.id.as_str()) && self.tells_settings(machine)
                })
                .and_then(|_| self.cloud_stand_in(&view.id)),
            _ => None,
        };
        self.code_state.told = told;
    }

    /// Whether the server says how the agent of `machine`'s session works, so it also takes a change of it.
    pub(super) fn tells_settings(&self, machine: &crate::machines::CloudView) -> bool {
        let session = machine.info.session_id.as_deref();
        let row = session.and_then(|session| self.machine_source.session_row(session));
        row.is_some_and(|row| row.mode.is_some())
    }

    /// Marks queued message `seq` as being sent now or taken back. False when a request for it is already on its way.
    pub(super) fn begin_queue_action(&mut self, seq: i64) -> bool {
        self.dock_mut().is_some_and(|dock| dock.acting.insert(seq))
    }

    fn dock_mut(&mut self) -> Option<&mut Dock> {
        match &mut self.view {
            View::Code(view) => Some(&mut view.dock),
            _ => None,
        }
    }

    /// The pointer came onto a queue row, or left it: the row under it opens to its whole message. A drag opens none.
    fn queue_row_hovered(&mut self, row: QueueRow, hovered: bool, cx: &mut Context<Self>) {
        let dragging = cx.has_active_drag();
        let Some(dock) = self.dock_mut() else {
            return;
        };
        let next = if hovered && !dragging {
            Some(row)
        } else if dock.hovered == Some(row) {
            None
        } else {
            return;
        };
        if dock.hovered != next {
            dock.hovered = next;
            cx.notify();
        }
    }

    /// The open session's request: thread, request ID, special card name if any, and input.
    fn pending_request(&self) -> Option<(String, String, Option<String>, Value)> {
        let View::Code(view) = &self.view else {
            return None;
        };
        let pending = view.dock.permissions.current(&view.blocks);
        match pending {
            Some(block @ Block::Approval { request_id, input, .. }) => Some((
                view.id.clone(),
                request_id.clone(),
                special_tool(block).map(str::to_owned),
                input.clone(),
            )),
            _ => None,
        }
    }

    /// Put the keyboard in the dock's request: a question's own answer, a plan's change, a tool's reason to deny.
    /// With no request waiting, the composer.
    pub(super) fn focus_pending_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.org_scope.active_board().is_some() {
            return;
        }
        let pending = self.pending_request();
        let tool = pending.as_ref().and_then(|(_, _, tool, _)| tool.as_deref());
        let field = match (tool, self.dock_mut()) {
            // The card, not a field: only the step on screen has its field, and the card's keys pick and go on.
            (Some(QUESTION_TOOL), Some(dock)) => {
                let card = dock.keys.card.clone();
                window.focus(&card, cx);
                return;
            }
            (Some(PLAN_TOOL), Some(dock)) => Some(dock.change.clone()),
            // A tool request: its Allow, so Enter answers it; the reason is a second step (Deny with a reason…).
            (_, Some(dock)) if pending.is_some() => {
                let allow = dock.keys.allow.clone();
                window.focus(&allow, cx);
                return;
            }
            _ => None,
        };
        match field {
            Some(field) => field.update(cx, |state, cx| state.focus(window, cx)),
            None => self.focus_composer(window, cx),
        }
    }

    /// Answer the open session's request.
    pub(super) fn answer(
        &mut self,
        decision: Decision,
        message: Option<String>,
        suggestion: Option<usize>,
        answers: Option<Map<String, Value>>,
        cx: &mut Context<Self>,
    ) {
        if self.org_scope.active_board().is_some() {
            return;
        }
        let Some((_, request, ..)) = self.pending_request() else {
            return;
        };
        self.composer.edit(cx, |composer, _| composer.note = None);
        self.send_answer(request, decision, suggestion, message, answers, cx);
    }

    /// Deny, with the reason typed, if any; the field empties.
    pub(super) fn deny_with_reason(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dock) = self.dock_mut() else {
            return;
        };
        let reason = dock.reason.clone();
        let message = reason.read(cx).value().trim().to_string();
        reason.update(cx, |state, cx| state.set_value("", window, cx));
        self.answer(Decision::Deny, Some(message).filter(|m| !m.is_empty()), None, None, cx);
    }

    /// No, keep planning: deny the plan, with what to change, if anything was typed.
    fn keep_planning(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dock) = self.dock_mut() else {
            return;
        };
        let change = dock.change.clone();
        let message = change.read(cx).value().trim().to_string();
        change.update(cx, |state, cx| state.set_value("", window, cx));
        self.answer(Decision::Deny, Some(message).filter(|m| !m.is_empty()), None, None, cx);
    }

    /// One of the plan's yeses: approve it, then leave plan mode for `mode`.
    fn implement_plan(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        let agent = self
            .code_session()
            .map(|session| session.agent)
            .unwrap_or(SessionAgent::Claude);
        let Some((thread, request, ..)) = self.pending_request() else {
            return;
        };
        let Some(runs) = self.runs(&thread) else {
            return;
        };
        runs.implement_plan(
            thread,
            request,
            mode,
            super::code_title::code_meter::permissions(agent, mode),
        );
        self.composer.edit(cx, |composer, _| composer.note = None);
        cx.notify();
    }

    /// Pick or unpick an option of question `ix`.
    fn pick_option(&mut self, ix: usize, label: String, cx: &mut Context<Self>) {
        let Some((_, _, _, input)) = self.pending_request() else {
            return;
        };
        let Some(question) = questions_of(&input).into_iter().nth(ix) else {
            return;
        };
        let Some(dock) = self.dock_mut() else {
            return;
        };
        // A single choice moves on by itself; a multiple choice waits for Next.
        if dock.question.pick(&question, label) {
            self.question_next(ix, cx);
        }
        cx.notify();
    }

    /// From question `from`, go to the next unanswered one, or to the review.
    fn question_next(&mut self, from: usize, cx: &mut Context<Self>) {
        let Some((_, _, _, input)) = self.pending_request() else {
            return;
        };
        let values = self.question_values(&questions_of(&input), cx);
        if let Some(to) = QuestionDraft::next(&values, from) {
            self.question_step(to, cx);
        }
    }

    /// Show question `to`, or the review when `to` is the number of questions.
    fn question_step(&mut self, to: usize, cx: &mut Context<Self>) {
        let Some((_, _, _, input)) = self.pending_request() else {
            return;
        };
        let count = questions_of(&input).len();
        let Some(dock) = self.dock_mut() else {
            return;
        };
        dock.question.step = to.min(count);
        dock.refocus = true;
        self.dock_request_changed(cx);
        cx.notify();
    }

    /// Enter on the question card: the next step once this one has an answer, and from the review it submits.
    fn question_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.org_scope.active_board().is_some() {
            return;
        }
        let Some((_, _, _, input)) = self.pending_request() else {
            return;
        };
        let values = self.question_values(&questions_of(&input), cx);
        let Some(dock) = self.dock_mut() else { return };
        if let Some(act) = dock.question.enter(&values) {
            self.question_act(act, window, cx);
        }
    }

    /// What a click or a key on the question card does.
    fn question_act(&mut self, act: QuestionAct, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            QuestionAct::Pick(ix, label) => self.pick_option(ix, label, cx),
            QuestionAct::Own(ix) => self.pick_custom(ix, false, cx),
            QuestionAct::Write(ix) => {
                let Some(other) = self.dock_mut().and_then(|dock| dock.others.get(ix).cloned()) else {
                    return;
                };
                other.update(cx, |state, cx| state.focus(window, cx));
            }
            QuestionAct::Step(ix) => self.question_step(ix, cx),
            QuestionAct::Next(ix) => self.question_next(ix, cx),
            QuestionAct::Skip => self.skip_question(window, cx),
            QuestionAct::Submit => self.submit_answers(window, cx),
        }
    }

    /// A plain key while a question shows and no text field has it: a number picks that option (the one after the
    /// options writes your own), Enter goes on, Left and Right move between steps. True when the card took the key.
    pub(super) fn question_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.org_scope.active_board().is_some() {
            return false;
        }
        let Some((_, _, tool, input)) = self.pending_request() else {
            return false;
        };
        if tool.as_deref() != Some(QUESTION_TOOL) || self.open_secret_request().is_some() {
            return false;
        }
        let View::Code(view) = &self.view else {
            return false;
        };
        let card =
            view.dock.keys.card.is_focused(window) || self.focus.is_focused(window) || window.focused(cx).is_none();
        if !card {
            return false;
        }
        let questions = questions_of(&input);
        let values = self.question_values(&questions, cx);
        let View::Code(view) = &self.view else {
            return false;
        };
        let Some(act) = view.dock.question.key(key, &questions, &values) else {
            return false;
        };
        if let Some(act) = act {
            self.question_act(act, window, cx);
        }
        true
    }

    /// Pick question `ix`'s own answer (`on`), or toggle it for a question with many answers.
    fn pick_custom(&mut self, ix: usize, typed: bool, cx: &mut Context<Self>) {
        let Some((_, _, _, input)) = self.pending_request() else {
            return;
        };
        let Some(question) = questions_of(&input).into_iter().nth(ix) else {
            return;
        };
        let Some(dock) = self.dock_mut() else {
            return;
        };
        dock.question.own(&question, typed);
        cx.notify();
    }

    /// Each question's answer as picked and typed now.
    fn question_values(&self, questions: &[Question], cx: &App) -> Vec<Vec<String>> {
        let View::Code(view) = &self.view else {
            return Vec::new();
        };
        let dock = &view.dock;
        dock.question.values(questions, |ix| {
            let other = dock.others.get(ix);
            other
                .map(|other| other.read(cx).value().to_string())
                .unwrap_or_default()
        })
    }

    /// Submit the answers to the agent's questions, once each has one.
    fn submit_answers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, _, _, input)) = self.pending_request() else {
            return;
        };
        let questions = questions_of(&input);
        let values = self.question_values(&questions, cx);
        if questions.is_empty() || values.iter().any(Vec::is_empty) {
            return;
        }
        let answers = question_answers(&questions, &values);
        let receipt = question_receipt(&questions, &values);
        // The words typed stay until the answer lands, so a refusal does not lose them. A secret goes now.
        let others = self.dock_mut().map(|dock| dock.others.clone()).unwrap_or_default();
        for (_, other) in questions.iter().zip(others).filter(|(question, _)| question.secret) {
            other.update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.answer(Decision::Allow, Some(receipt), None, Some(answers), cx);
    }

    fn skip_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_others(window, cx);
        self.answer(Decision::Deny, Some(SKIPPED.into()), None, None, cx);
    }

    fn clear_others(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dock) = self.dock_mut() else {
            return;
        };
        for other in dock.others.clone() {
            other.update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    /// Open a menu, or close it. Its chip calls this through `menu_trigger`.
    pub(super) fn toggle_dock_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        let Some(dock) = self.dock_mut() else {
            return;
        };
        dock.menu = if dock.menu == Some(menu) { None } else { Some(menu) };
        cx.notify();
    }

    /// Whether the open session's dock shows this menu.
    pub(super) fn dock_menu_is(&self, menu: Menu) -> bool {
        matches!(&self.view, View::Code(view) if view.dock.menu == Some(menu))
    }

    /// Open a menu from the slash menu (`/model`, `/effort`): as its chip does, the model's with its search ready.
    pub(super) fn open_dock_menu(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dock) = self.dock_mut() else {
            return;
        };
        dock.menu = Some(menu);
        if menu == Menu::Model {
            self.prepare_model_search(window, cx);
        }
        cx.notify();
    }

    pub(super) fn close_dock_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(dock) = self.dock_mut()
            && dock.menu.take().is_some()
        {
            cx.notify();
        }
    }

    /// Change the open session's model, effort or mode.
    pub(super) fn update_session(
        &mut self,
        model: Option<Option<String>>,
        effort: Option<Option<Effort>>,
        mode: Option<PermissionMode>,
        cx: &mut Context<Self>,
    ) {
        if let Some(session) = self.code_session()
            && let Some(runs) = self.runs(&session.id)
        {
            let id = session.id.clone();
            let values = session.picker_values();
            let agent = session.agent;
            let next = match (&model, effort) {
                (Some(model), None) => effort::effort_after_model_change(
                    agent,
                    &self.agent_catalog(agent),
                    model.as_deref(),
                    effort::ModelEffort::for_session(session.parent.as_deref(), values.effort),
                ),
                (_, explicit) => explicit.unwrap_or(values.effort),
            };
            let pair = (model.is_some() || effort.is_some()).then(|| (model.clone().unwrap_or(values.model), next));
            let effort = effort.or_else(|| {
                model.as_ref().and_then(|_| {
                    effort::model_effort_update(
                        next,
                        effort::EffortState {
                            confirmed: session.effort,
                            shown: values.effort,
                        },
                    )
                })
            });
            let org = self.session_pick_org(cx);
            // The mode is this session's alone: only a model pick carries over to New session.
            let pick = self.code_form.start_session_pick(agent, pair);
            let answer = runs.update(id.clone(), model, effort, mode);
            cx.spawn(async move |this, cx| {
                let answer = answer.await.unwrap_or_else(|_| {
                    Err("The settings update answer was lost. Check the current settings before retrying.".into())
                });
                if let Err(error) = this.update(cx, |this, cx| {
                    if let View::Code(view) = &mut this.view
                        && view.id == id
                    {
                        match &answer {
                            Ok(_) => {
                                let refusal = view.dock.update_refusal.take();
                                if this.composer.state(cx).note == refusal {
                                    this.composer.set_note(None, cx);
                                }
                            }
                            Err(error) => {
                                let note: SharedString = crate::machine_view::plain_error(error).into();
                                view.dock.update_refusal = Some(note.clone());
                                this.composer.pass_note(note, cx);
                            }
                        }
                    }
                    if answer.is_ok() && org == this.session_pick_org(cx) {
                        this.accept_session_pick(org, pick);
                    }
                    this.refresh_code(cx);
                    cx.notify();
                }) {
                    log::debug!("Could not show the session settings update: {error}");
                }
            })
            .detach();
        }
        if let Some(dock) = self.dock_mut() {
            dock.menu = None;
        }
        cx.notify();
    }

    /// ⇧Tab at the start of the prompt: the next mode, in the menu's order, for the open session or the new one. False
    /// when the caret is not at the start, or there is no Code session to set, so the key goes on to the text.
    pub(super) fn cycle_mode_at_prompt(&mut self, cx: &mut Context<Self>) -> bool {
        if !crate::canon_preview::shift_tab_modes() {
            return false;
        }
        let composer = self.composer.text.read(cx);
        if composer.cursor() != 0 || !composer.selected_range().is_empty() {
            return false;
        }
        match &self.view {
            View::Code(_) => {
                let Some(session) = self.code_session() else {
                    return false;
                };
                self.cycle_open_session_mode(session.agent, session.picker_values().mode, session.started_mode, cx);
                true
            }
            View::NewCode => {
                let offered = nexus_workbench::harness::harness(self.code_form.agent).offered_modes();
                if let Some(next) = next_prompt_mode(self.code_form.mode, offered) {
                    self.code_form.mode = next;
                    self.code_form.remember_mode();
                    cx.notify();
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn cycle_open_session_mode(
        &mut self,
        agent: SessionAgent,
        current: PermissionMode,
        started: Option<PermissionMode>,
        cx: &mut Context<Self>,
    ) {
        match nexus_workbench::cycle::next_session_mode(agent, current, started) {
            Ok(Some(next)) => self.update_session(None, None, Some(next), cx),
            Ok(None) => {}
            Err(text) => {
                self.show_notice(text, None, std::time::Duration::from_secs(8), cx);
            }
        }
    }

    /// Turn the open session's fast mode on or off (`wb_thread_update`). A running agent takes it at its next model call.
    pub(super) fn set_session_fast(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.code_session().map(|session| session.id.clone())
            && let Some(runs) = self.runs(&id)
        {
            runs.update_session(UpdateArgs {
                thread_id: id,
                fast: Some(on),
                ..UpdateArgs::default()
            });
        }
        if let Some(dock) = self.dock_mut() {
            dock.menu = None;
        }
        cx.notify();
    }

    /// A new session the person started with Speed Fast takes fast mode once it is made. Its first turn has started,
    /// so the agent takes it at its next model call.
    pub(super) fn start_fast(&self, id: &str) {
        if let Some(runs) = self.runs(id) {
            runs.update_session(UpdateArgs {
                thread_id: id.to_string(),
                fast: Some(true),
                ..UpdateArgs::default()
            });
        }
    }

    /// Whether the session's model has fast mode (`effort::has_fast`): the model picked, else the one the agent reported
    /// running, else the one Default runs.
    pub(super) fn session_has_fast(&self, session: &CodeSession) -> bool {
        let model = session.picker_values().model.or_else(|| {
            session
                .connection
                .as_ref()
                .and_then(|connection| connection.model.clone())
        });
        effort::has_fast(
            session.agent,
            session.via,
            &self.agent_catalog(session.agent),
            model.as_deref(),
        )
    }

    /// Under the session while nothing waits for an answer: the composer, with what waits for the agent at its top
    /// ([`Self::render_code_on_queue`]).
    pub(super) fn render_code_composer(&self, view: &CodeView, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let plan = view.blocks.iter().find_map(|block| match block {
            Block::Plan(todos) => Some(todos.as_slice()),
            _ => None,
        });
        v_flex()
            .w_full()
            .gap(px(8.))
            .when_some(plan, |dock, todos| {
                dock.child(todo_bar(
                    todos,
                    view.dock.todos_open,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        if let View::Code(view) = &mut this.view {
                            view.dock.todos_open = !view.dock.todos_open;
                            cx.notify();
                        }
                    }),
                ))
            })
            .children(self.render_crew_line(&view.id, palette, cx))
            .when_some(self.code_session().and_then(|session| session.limited), |dock, stop| {
                dock.child(self.render_limit_stop(view, stop, palette, cx))
            })
            .children(self.render_continue_bar(view, palette, cx))
            .children(self.render_usage_warning(palette, cx))
            // Cached on a frame where it did not change, as in the chat's dock (`composer_cache.rs`): the session's
            // output draws its transcript and not the composer. Its looping marks paint over it from their own view
            // (`composer_marks.rs`); the box holds both, so the dock's gap stays one.
            .child(
                div()
                    .w_full()
                    .child(self.composer.cached_element())
                    .child(self.composer.marks_element()),
            )
            .into_any_element()
    }

    /// The row over the composer when the person's plan stopped the turn at its usage limit (`composer.tsx`'s
    /// `LimitBar`): what happened and when it resets, Continue now, and Continue at reset (or Turn off) when the plan
    /// said when. The text and when it shows are `nexus_workbench::limit_stop`'s, shared with the Nexus app.
    fn render_limit_stop(
        &self,
        view: &CodeView,
        stop: LimitStop,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut text = limit_stop::text(stop, chrono::Utc::now().timestamp_millis(), &chrono::Local);
        if self
            .session_accounts()
            .is_some_and(|accounts| accounts.another_has_room())
            || self
                .cloud_session_accounts()
                .is_some_and(|rows| rows.iter().any(|row| !row.checked && row.offered))
        {
            text = format!("{text} {}", super::session_accounts::PICK_ANOTHER);
        }
        let (now, schedule) = (view.id.clone(), view.id.clone());
        let scheduling = stop.resets_at.map(|_| {
            let on = !stop.scheduled;
            let button = if on {
                action_button(
                    "limit-schedule",
                    Some(Lucide::Clock),
                    tr("Continue at reset"),
                    false,
                    palette,
                )
            } else {
                action_button("limit-schedule", None, tr("Turn off"), false, palette)
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                if let Some(runs) = this.runs(&schedule) {
                    runs.update_session(UpdateArgs {
                        thread_id: schedule.clone(),
                        continue_at_reset: Some(on),
                        ..UpdateArgs::default()
                    });
                }
                cx.notify();
            }))
        });
        super::interrupt_bars::bar_row("limit-stop", palette)
            .child(div().flex_1().min_w(px(0.)).child(text))
            .child(h_flex().flex_none().gap(px(8.)).children(scheduling).child(
                action_button("limit-continue", Some(Lucide::Play), tr("Continue now"), true, palette).on_click(
                    cx.listener(move |this, _, _, cx| {
                        // As the Nexus app's Continue: the composer's draft stays where it is.
                        if let Some((runs, route)) = this.routed(&now) {
                            runs.send(
                                &route,
                                nexus_desktop_sessions::send_once::new_id(),
                                nexus_workbench::CONTINUE.to_string(),
                                Default::default(),
                                false,
                            );
                        }
                        cx.notify();
                    }),
                ),
            ))
            .into_any_element()
    }

    /// What waits for the agent, at the composer's top, one "On queue" row each: first the messages sent into the
    /// running turn, which the agent reads at its next step and which can no longer be taken back, then the ones
    /// queued behind the turn, which can go in now, be rewritten or be taken back. Each leaves for the transcript
    /// where the agent reads it, with its Read.
    pub(super) fn render_code_on_queue(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let View::Code(view) = &self.view else {
            return None;
        };
        let sent = self.sent_on_queue();
        let queued: Vec<(i64, &str)> = view
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Queued { seq, text } => Some((*seq, text.as_str())),
                _ => None,
            })
            .collect();
        // Messages on their way to the session's machine while it is asleep, starting or reconnecting, that wait behind
        // a turn or another message (`outgoing.rs`): first, as the oldest of what waits. The one that starts the next
        // turn is in the transcript instead.
        let outgoing: Vec<&str> = if self.cloud_delivering(&view.id) {
            self.cloud_ui
                .sessions
                .outgoing()
                .unseen_at(&view.id, &view.blocks, super::cloud_outgoing::Place::Queue)
        } else {
            Vec::new()
        };
        let waiting_rows = self.waiting_rows(palette, cx);
        if sent.is_empty()
            && queued.is_empty()
            && outgoing.is_empty()
            && waiting_rows.is_empty()
            && view.dock.commands.is_empty()
        {
            return None;
        }
        let outgoing_rows: Vec<AnyElement> = outgoing
            .iter()
            .enumerate()
            .map(|(ix, text)| {
                on_queue_row(
                    ("on-queue-outgoing", ix),
                    on_queue_words(queue_line(text), text, false, palette),
                    None,
                    palette,
                )
                .debug_selector(move || format!("on-queue-outgoing-{ix}"))
                .tooltip(waits_tooltip)
                .into_any_element()
            })
            .collect();
        // Nexus commands typed during the turn: they run when it ends, after the messages above. Only X applies. A
        // command is one short line: it never opens.
        let command_rows = view.dock.commands.iter().map(|command| {
            let id = command.id;
            let line = command.line();
            on_queue_row(
                ("queued-command", id),
                on_queue_words(queue_line(&line), &line, false, palette),
                None,
                palette,
            )
            .child(
                queue_actions(ON_QUEUE_LINE).child(
                    icon_button(("queued-command-take-back", id), Lucide::X, palette)
                        .tip_icon(tr("Take back"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.take_back_command(id, cx);
                            this.focus_composer(window, cx);
                        })),
                ),
            )
            .into_any_element()
        });
        // The row under the pointer opens to its whole message, as a stacked reply does; none opens while a rewrite
        // holds the queue or a row is dragged.
        let rewriting = view.dock.rewriting();
        // Any message rewritten, the machine's or one still on this computer: the rows rest.
        let editing = view.dock.queued_edit.is_some();
        let still = !editing && !cx.has_active_drag();
        let open = |row: QueueRow, text: &str| still && view.dock.hovered == Some(row) && queue_opens(text);
        let mut any_open = false;
        let sent_rows: Vec<AnyElement> = sent
            .iter()
            .map(|message| {
                let row = QueueRow::Sent(message.seq);
                let opened = open(row, &message.text);
                any_open |= opened;
                on_queue_row(
                    ("on-queue-sent", message.seq as u64),
                    on_queue_words(message.chip_text(), &message.text, opened, palette),
                    None,
                    palette,
                )
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.queue_row_hovered(row, *hovered, cx)))
                .into_any_element()
            })
            .collect();
        let thread = view.id.clone();
        let can_steer = self.code_can_steer();
        // While one is rewritten in the composer (`queued_edit.rs`), it says so in its place and the others rest: dimmed,
        // their actions off, until Save or Cancel.
        let classic = !crate::paths::minimal_composer();
        let queued_rows: Vec<AnyElement> = queued
            .iter()
            .enumerate()
            .map(|(ix, &(seq, text))| {
                if rewriting == Some(seq) {
                    return super::queued_edit::editing_row(("queued", ix), classic, palette)
                        .child(
                            icon_button(("queued-edit-cancel", ix), Lucide::X, palette)
                                .aria_label(tr("Cancel the edit"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.cancel_queued_edit(window, cx);
                                })),
                        )
                        .into_any_element();
                }
                if editing {
                    // The row's words, at rest, faded with its neighbours over `motion::HOVER` (`motion::fade_to`).
                    let resting = on_queue_row(
                        ("queued", ix),
                        on_queue_words(queue_line(text), text, false, palette),
                        None,
                        palette,
                    )
                    .child(
                        queue_actions(ON_QUEUE_LINE)
                            .when(can_steer, |actions| {
                                actions.child(
                                    text_button(("queued-steer", ix), tr("Send now"), false, palette).cursor_default(),
                                )
                            })
                            .child(icon_button(("queued-edit", ix), Lucide::Pencil, palette).cursor_default())
                            .child(icon_button(("queued-take-back", ix), Lucide::X, palette).cursor_default()),
                    );
                    return motion::fade_to(resting, ("queued-resting", ix), super::queued_edit::RESTING_OPACITY)
                        .into_any_element();
                }
                let (steer, cancel, edit) = (thread.clone(), thread.clone(), text.to_string());
                let acting = view.dock.acting.contains(&seq);
                // A queue of two or more reorders: drag a row's grip onto another row.
                let drag = (queued.len() > 1 && !acting).then(|| {
                    let drag = QueuedDrag::new(thread.clone(), seq, queue_line(text).into(), palette);
                    grip(("queued-grip", ix), drag, palette).tip_icon(tr("Drag to reorder"))
                });
                let target = palette.hover;
                let fresh = view.dock.fresh == Some(seq);
                let hover = QueueRow::Queued(seq);
                let opened = !acting && open(hover, text);
                any_open |= opened;
                // The whole message, open: a click on it rewrites it, as a stacked reply's text does.
                let rewrite = text.to_string();
                let words = on_queue_words(queue_line(text), text, opened, palette).when(opened, |words| {
                    words
                        .debug_selector(move || format!("queued-words-{seq}"))
                        .cursor_text()
                        .on_click(cx.listener(move |this, _, window, cx| this.edit_queued(seq, &rewrite, window, cx)))
                });
                let row =
                    on_queue_row(("queued", ix), words, drag, palette)
                        .debug_selector(move || format!("queued-row-{seq}"))
                        .on_hover(
                            cx.listener(move |this, hovered: &bool, _, cx| this.queue_row_hovered(hover, *hovered, cx)),
                        )
                        .when(acting, |row| row.opacity(0.5))
                        // The row a drop would land on lights up; the dragged row itself does not.
                        .drag_over::<QueuedDrag>(move |style, drag, _, _| {
                            if drag.seq() == seq {
                                style
                            } else {
                                style.rounded(px(8.)).bg(target)
                            }
                        })
                        .on_drop(cx.listener(move |this, drag: &QueuedDrag, _, cx| this.drop_queued(drag, seq, cx)))
                        .child(
                            queue_actions(ON_QUEUE_LINE)
                                .when(can_steer, |actions| {
                                    actions.child(
                                        text_button(("queued-steer", ix), tr("Send now"), false, palette).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                if !this.begin_queue_action(seq) {
                                                    return;
                                                }
                                                if let Some(runs) = this.runs(&steer) {
                                                    runs.queue_steer(steer.clone(), seq);
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                })
                                .child(
                                    icon_button(("queued-edit", ix), Lucide::Pencil, palette)
                                        .tip_icon(tr("Edit"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.edit_queued(seq, &edit, window, cx)
                                        })),
                                )
                                .child(
                                    icon_button(("queued-take-back", ix), Lucide::X, palette)
                                        .tip_icon(tr("Take back"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if !this.begin_queue_action(seq) {
                                                return;
                                            }
                                            if let Some(runs) = this.runs(&cancel) {
                                                runs.queue_cancel(cancel.clone(), seq);
                                            }
                                            this.focus_composer(window, cx);
                                            cx.notify();
                                        })),
                                ),
                        );
                // A rewrite just saved: the row's new words fade in once (`motion::fade_in`, `motion::UI`).
                if fresh {
                    motion::fade_in(row, ("queued-fresh", seq as u64)).into_any_element()
                } else {
                    row.into_any_element()
                }
            })
            .collect();
        // In a classic box a hairline under the rows parts them from the text; in the minimal composer's tray nothing
        // is under them. A long queue scrolls (about five rows show), as chat's; while a row is open the cap grows by as
        // much as it can open, so the list never clips it. In the tray, a rewrite adds a note that the queue waits; the
        // classic box says it in the composer's head instead.
        let held = (editing && !classic).then(|| super::queued_edit::hold_note(palette));
        // They wait for the person: Resume lets them go.
        let resume = (!editing && self.resumable().is_some()).then(|| {
            held_header(queued.len(), None, palette)
                .pb(px(4.))
                .child(
                    text_button("code-queue-resume", tr("Resume"), true, palette)
                        .debug_selector(|| "code-queue-resume".into())
                        .on_click(cx.listener(|this, _, _, cx| this.resume_queue(cx))),
                )
                .into_any_element()
        });
        let cap = ON_QUEUE_CAP + if any_open { QUEUE_OPEN_EXTRA } else { 0. };
        Some(
            v_flex()
                .id("code-on-queue")
                .mx(px(12.))
                .pt(px(8.))
                .pb(px(4.))
                .when(classic, |rows| rows.border_b_1().border_color(palette.border))
                .child(motion::reveal("code-on-queue-resume", resume.is_some(), resume))
                .child(
                    v_flex()
                        .id("code-on-queue-rows")
                        .w_full()
                        .max_h(px(cap))
                        .overflow_y_scroll()
                        .children(outgoing_rows)
                        .children(waiting_rows)
                        .children(sent_rows)
                        .children(queued_rows)
                        .children(command_rows),
                )
                .child(motion::reveal("code-on-queue-held", held.is_some(), held))
                .into_any_element(),
        )
    }

    /// The cloud session's messages still on this computer (`cloud/waiting.rs`): those sent while it starts, each
    /// behind the first, then those behind a message on its way to its waking machine (`cloud_outgoing.rs`). Each can be
    /// rewritten in the composer, taken back, or sent now when it waits for the turn. While one is rewritten, it says so
    /// in its place and the others rest.
    fn waiting_rows(&self, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let View::Code(view) = &self.view else {
            return Vec::new();
        };
        let editing = view.dock.rewriting_waiting();
        let resting = view.dock.queued_edit.is_some();
        let classic = !crate::paths::minimal_composer();
        let row = |place: WaitingPlace, message: crate::cloud::waiting::Message| {
            let id = message.id;
            // Element names by queue: a start's rows keep theirs.
            let [row_id, send_id, edit_id, remove_id, resting_id] = match place {
                WaitingPlace::Start => [
                    "on-queue-waiting",
                    "waiting-send-now",
                    "waiting-edit",
                    "waiting-remove",
                    "waiting-resting",
                ],
                WaitingPlace::Machine => [
                    "on-queue-held",
                    "held-send-now",
                    "held-edit",
                    "held-remove",
                    "held-resting",
                ],
            };
            if editing == Some((id, place)) {
                return super::queued_edit::editing_row((row_id, id), classic, palette)
                    .child(
                        icon_button(("waiting-edit-cancel", id), Lucide::X, palette)
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tr("Cancel the edit")).build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_queued_edit(window, cx);
                            })),
                    )
                    .into_any_element();
            }
            let words = match message.text.trim() {
                "" => tr("Attached files").to_string(),
                text => text.to_string(),
            };
            let words = on_queue_words(queue_line(&words), &words, false, palette);
            if resting {
                // At rest while another message is rewritten, faded over `motion::HOVER` (`motion::fade_to`).
                let row = on_queue_row((row_id, id), words, None, palette).child(
                    queue_actions(ON_QUEUE_LINE)
                        .when(message.queued, |actions| {
                            actions.child(text_button((send_id, id), tr("Send now"), false, palette).cursor_default())
                        })
                        .child(icon_button((edit_id, id), Lucide::Pencil, palette).cursor_default())
                        .child(icon_button((remove_id, id), Lucide::X, palette).cursor_default()),
                );
                return motion::fade_to(row, (resting_id, id), super::queued_edit::RESTING_OPACITY).into_any_element();
            }
            on_queue_row((row_id, id), words, None, palette)
                .debug_selector(move || format!("{row_id}-{id}"))
                .child(
                    queue_actions(ON_QUEUE_LINE)
                        .when(message.queued, |actions| {
                            actions.child(
                                text_button((send_id, id), tr("Send now"), false, palette)
                                    .debug_selector(move || format!("{send_id}-{id}"))
                                    .on_click(cx.listener(move |this, _, _, cx| this.send_waiting_now(place, id, cx))),
                            )
                        })
                        .child(
                            icon_button((edit_id, id), Lucide::Pencil, palette)
                                .debug_selector(move || format!("{edit_id}-{id}"))
                                .tip_icon(tr("Edit"))
                                .on_click(
                                    cx.listener(move |this, _, window, cx| this.edit_waiting(place, id, window, cx)),
                                ),
                        )
                        .child(
                            icon_button((remove_id, id), Lucide::X, palette)
                                .debug_selector(move || format!("{remove_id}-{id}"))
                                .aria_label(tr("Remove"))
                                .on_click(
                                    cx.listener(move |this, _, window, cx| this.drop_waiting(place, id, window, cx)),
                                ),
                        ),
                )
                .tooltip(waits_tooltip)
                .into_any_element()
        };
        let start = self
            .starting_cloud()
            .map(|start| start.waiting.messages())
            .unwrap_or_default();
        let machine = self
            .cloud_ui
            .held
            .held(&view.id)
            .map(|held| held.messages())
            .unwrap_or_default();
        let start = start.into_iter().map(|message| row(WaitingPlace::Start, message));
        let machine = machine.into_iter().map(|message| row(WaitingPlace::Machine, message));
        start.chain(machine).collect()
    }

    /// The session's model and effort chips, in the composer's toolbar (`effort-menu.tsx`, the model chip beside it).
    pub(super) fn render_code_chips(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let (Some(session), View::Code(view)) = (self.code_session(), &self.view) else {
            return div().into_any_element();
        };
        let shown = session.picker_values();
        let catalog = self.agent_catalog(session.agent);
        // After a restart the agent's models are not read yet: the last turn still names the model, not the agent.
        let ran = last_turn_model(&view.blocks, session.agent);
        let model_label: SharedString =
            code_model_chip_label(session, shown.model.as_deref(), shown.waiting_model, ran, &catalog).into();
        let efforts = self.session_efforts(session);
        let fast = self.session_has_fast(session);
        let effort_label: SharedString = match shown.effort {
            Some(effort) => EFFORTS
                .iter()
                .find(|(level, _)| *level == effort)
                .map(|(_, label)| *label)
                .unwrap_or("Default")
                .into(),
            None => "Default".into(),
        };
        let effort_label: SharedString = if session.fast_shown() && fast {
            format!("{effort_label} · Fast").into()
        } else {
            effort_label
        };
        // The effort shows for a model that takes one, or while Fast lives in the panel.
        let show_effort = !efforts.is_empty() || fast;
        let mode_note = mode_note(session.agent, shown.mode);
        let waiting = shown.waiting_model || shown.waiting_effort || shown.waiting_mode;
        let open = view.dock.menu;
        // One chip, as a new session's: "[mark] Opus 5.5 High", the model bright and the effort quieter. It opens the
        // model panel, which holds the model, the reasoning, the speed and the permissions. A mode other than the
        // agent's default adds its shield, so a session that runs freer says so.
        let tip_effort = show_effort.then(|| effort_label.clone());
        h_flex()
            .min_w_0()
            .flex_shrink(1.)
            .child(
                div()
                    .min_w_0()
                    .flex_shrink(1.)
                    .relative()
                    .child(
                        model_chip_with_mark(
                            "code-model-chip",
                            ModelChipLook {
                                maker: super::model_menu::harness_mark(session.agent),
                                model: model_label.clone(),
                                effort: show_effort.then(|| effort_label.clone()),
                                shield: mode_note.as_ref().map(|note| (note.icon, note.risky)),
                                waiting,
                                open: open == Some(Menu::Model),
                            },
                            super::model_menu::session_mark(session, 14., palette),
                            palette,
                        )
                        // The model and effort are words on the chip. Only what it shows without words gets a
                        // tooltip: the dim of a change that applies later, and the shield of a mode.
                        .when(waiting || mode_note.is_some(), |chip| {
                            let mut text = model_label.to_string();
                            if let Some(effort) = &tip_effort {
                                text = format!("{text} · Effort {effort}");
                            }
                            if let Some(note) = &mode_note {
                                text = format!("{text} · {}", note.name);
                            }
                            if waiting {
                                text = format!("{text}. {}", nexus_workbench::picker_values::APPLIES_LATER);
                            }
                            chip.tip_status(text)
                        })
                        .menu_trigger(
                            open == Some(Menu::Model),
                            cx,
                            |this| this.dock_menu_is(Menu::Model),
                            |this, window, cx| {
                                this.toggle_dock_menu(Menu::Model, cx);
                                if this.dock_menu_is(Menu::Model) {
                                    this.prepare_model_search(window, cx);
                                } else {
                                    this.focus_composer(window, cx);
                                }
                            },
                        ),
                    )
                    .when_some(
                        motion::presence("dock-model-menu", open == Some(Menu::Model), cx),
                        |frame, phase| {
                            // The same menu as a new session's, its rail narrowed to this session's agent.
                            let menu = phase.menu("dock-model-menu", 4., self.render_launch_model_menu(palette, cx));
                            frame.child(menu_layer(menu, Anchor::BottomLeft))
                        },
                    ),
            )
            .into_any_element()
    }

    /// The agent's models, as it reported them: (id, name).
    pub(super) fn session_models(&self, session: &CodeSession) -> Vec<(String, String)> {
        self.code_agents
            .iter()
            .find(|info| info.agent == session.agent)
            .and_then(|info| info.models.as_ref())
            .map(|models| {
                models
                    .iter()
                    .filter(|model| !crate::code::is_default_entry(model))
                    .map(|model| (model.id.clone(), model.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The levels the active model reports, or the catalog's choices for the selected model.
    pub(super) fn session_efforts(&self, session: &CodeSession) -> Vec<(Effort, &'static str)> {
        effort::session_options(
            session.agent,
            &self.agent_catalog(session.agent),
            &session.picker_values(),
            session
                .connection
                .as_ref()
                .and_then(|connection| connection.model_efforts.as_ref()),
        )
    }

    /// The open session's agent, as a card names it.
    fn asking_agent(&self) -> SharedString {
        self.code_session()
            .map(|session| {
                super::session_peek::session_agent_label(session, agent_name)
                    .to_owned()
                    .into()
            })
            .unwrap_or_else(|| tr("The agent"))
    }

    /// The tallest a question or a plan may be. No permission shows beside it, but a running command can.
    fn card_room(&self, view: &CodeView, cx: &mut Context<Self>) -> f32 {
        let groups = usize::from(self.side.command_activity(cx).is_some());
        view.dock.tray_layout.card_limit(&self.code_pane, groups)
    }

    /// The agent's questions (`nexus_desktop_transcript::prompts::question`).
    pub(super) fn render_question(
        &self,
        view: &CodeView,
        input: &Value,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let questions = questions_of(input);
        let values = self.question_values(&questions, cx);
        let card = QuestionCard {
            name: &self.asking_agent(),
            questions: &questions,
            values: &values,
            draft: &view.dock.question,
            others: &view.dock.others,
            waits: input.get("isBlocking").and_then(Value::as_bool) != Some(false),
            focus: &view.dock.keys.card,
            problem: self.render_card_problem(palette, cx),
            room: self.card_room(view, cx),
        };
        let this = cx.weak_entity();
        let on: OnQuestion = Rc::new(move |act, window, cx| {
            // The window closed under the click: there is nothing left to answer.
            this.update(cx, |this, cx| this.question_act(act, window, cx)).ok();
        });
        question_card(card, &on, palette)
    }

    /// The plan the agent wants to start on (`nexus_desktop_transcript::prompts::plan`).
    pub(super) fn render_plan(
        &self,
        view: &CodeView,
        request: &str,
        input: &Value,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = view.dock.plan.as_ref().map(|(_, body)| {
            transcript::prose(crate::external_link::text_view(body).selectable(true), palette).into_any_element()
        });
        let card = PlanCard {
            request,
            name: &self.asking_agent(),
            plan: plan_of(input),
            body,
            change: &view.dock.change,
            canon: crate::canon_preview::transcript_actions(),
            elsewhere: true,
            problem: self.render_card_problem(palette, cx),
            room: self.card_room(view, cx),
        };
        let this = cx.weak_entity();
        let on: OnPlan = Rc::new(move |act, window, cx| {
            // As for a question.
            this.update(cx, |this, cx| match act {
                PlanAct::Implement(mode) => this.implement_plan(mode, cx),
                PlanAct::KeepPlanning => this.keep_planning(window, cx),
                PlanAct::Elsewhere => this.implement_in_new_session(window, cx),
            })
            .ok();
        });
        plan_card(card, &on, palette)
    }

    /// The last command's error, on a card (the composer, where it shows otherwise, is hidden under the card). A used-up
    /// budget is its amber line, never red text (`limit_line.rs`).
    fn render_card_problem(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        if let Some(line) = self.render_card_limit(palette, cx) {
            return line;
        }
        // The answer is on its way. A sleeping cloud machine wakes for it first, which can take a minute.
        if let (View::Code(view), Some((_, request, ..))) = (&self.view, self.pending_request())
            && view.dock.permissions.is_busy(&request)
        {
            return div()
                .debug_selector(|| "card-sending".into())
                .text_size(px(13.))
                .text_color(palette.muted)
                .child(tr("Sending your answer…"))
                .into_any_element();
        }
        // Why the answer to this card failed comes first: it is about the card.
        let failed = match (&self.view, self.pending_request()) {
            (View::Code(view), Some((_, request, ..))) => view
                .dock
                .permissions
                .error(&request)
                .map(|error| SharedString::from(error.clone())),
            _ => None,
        };
        match failed.or_else(|| self.composer.state(cx).note.clone()) {
            Some(note) => div()
                .text_size(px(13.))
                .text_color(palette.destructive)
                .child(super::message_text::MessageText::new("card-problem", note))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

/// A hairline between a menu's groups (`ui::menu`).
pub(super) use crate::ui::menu::menu_divider;

pub(crate) use crate::ui::menu::{
    MenuTrigger, glass_menu_box, menu_box, menu_item_hover, menu_label, menu_row, menu_row_still,
};

// A menu over the art has an absolute frosted layer that covers its padding box (`launch_box`). The patched GPUI
// (`vendor/README.md`) must not add the padding to it again: the menu scrolled past its end, and a strip with no
// background opened under its last row. A layer that reaches past the box still scrolls it.
#[cfg(test)]
mod menu_box_scroll {
    use gpui_kit::{
        Context, IntoElement, ParentElement as _, Pixels, Render, ScrollHandle, StatefulInteractiveElement as _,
        Styled as _, TestAppContext, Window, WindowAppearance, div, px,
    };

    struct Menu {
        scroll: ScrollHandle,
        reach: Pixels,
    }

    impl Render for Menu {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let palette =
                crate::palette::Palette::for_choice(crate::palette::ThemeChoice::Dark, WindowAppearance::Dark);
            div().size_full().child(
                super::menu_box("test-menu", 300., palette)
                    .relative()
                    .h(px(120.))
                    .track_scroll(&self.scroll)
                    .child(div().absolute().inset_0())
                    .child(div().absolute().top_0().left_0().w(px(10.)).h(self.reach))
                    .child(div().flex_none().h(px(40.))),
            )
        }
    }

    fn max_scroll(reach: f32, cx: &mut TestAppContext) -> Pixels {
        cx.update(gpui_kit::init);
        let scroll = ScrollHandle::new();
        let (_, cx) = cx.add_window_view({
            let scroll = scroll.clone();
            move |_, _| Menu {
                scroll,
                reach: px(reach),
            }
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        scroll.max_offset().y
    }

    #[gpui_kit::test]
    fn a_layer_over_the_padding_box_does_not_scroll_the_menu(cx: &mut TestAppContext) {
        assert_eq!(max_scroll(10., cx), px(0.));
    }

    #[gpui_kit::test]
    fn a_layer_past_the_box_scrolls_it_as_far_as_it_reaches(cx: &mut TestAppContext) {
        // The layer starts inside the 1px border: 1 + 149 ends 30px past the 120px box.
        assert_eq!(max_scroll(149., cx), px(30.));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "code_dock_focus_tests.rs"]
mod focus_tests;

#[cfg(test)]
#[path = "queued_hover_tests.rs"]
mod queued_hover_tests;
