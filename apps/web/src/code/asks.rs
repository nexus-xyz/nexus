//! What the agent asks, and the person's answers: a permission, questions or a plan. The cards and their rules are
//! Desktop's (`nexus_desktop_transcript::prompts`); this module keeps their state and sends the answers through the
//! core protocol (`answerSessionPrompt`). `cards.rs` draws them.

use std::collections::{BTreeMap, HashSet};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::text::TextViewState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_command_tray::{Layout, Pane};
use nexus_desktop_transcript::agent_questions::{
    PLAN_TOOL, QUESTION_TOOL, Question, plan_of, question_receipt, questions_of,
};
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::prompts::keys::{ApprovalKeys, Focus, KeyAnswer, answer_key};
use nexus_desktop_transcript::prompts::permission::{RequestAct, TrayAct};
use nexus_desktop_transcript::prompts::plan::{PlanAct, plan_body};
use nexus_desktop_transcript::prompts::question::{QUESTIONS, QuestionAct, QuestionDraft, SKIPPED};
use nexus_desktop_transcript::prompts::queue::PermissionQueue;
use nexus_desktop_transcript::prompts::words::tool_request;
use nexus_desktop_ui::i18n::tr;
use nexus_protocol::args::AnswerSessionPromptArgs;
use nexus_protocol::ops::AnswerSessionPrompt;
use nexus_protocol::turns::Decision;
use nexus_protocol_client::{CallError, Client};
use nexus_session_types::event::PermissionMode;
use web_time::Instant;

use super::CodeSession;
use super::log::Asks;
use crate::notice;

/// The state of the place under the transcript: which card shows, what the person picked, and its fields.
pub(super) struct Dock {
    pub permissions: PermissionQueue,
    pub keys: ApprovalKeys,
    pub question: QuestionDraft,
    /// The request on the card: another one starts the picks again.
    on_card: Option<String>,
    /// Made at the first frame: a field needs its window.
    pub fields: Option<Fields>,
    /// The question whose fields were cleared and masked.
    cleared_for: Option<String>,
    /// The step changed, or a question came: the keys go to the card, off a field that no longer shows.
    refocus: bool,
    /// The plan as Markdown, with its request.
    pub plan: Option<(String, Entity<TextViewState>)>,
    /// The question or plan whose answer is on its way.
    sending: Option<String>,
    /// The requests answered here that the server still lists.
    answered: HashSet<String>,
    /// Why the last answer to a question or a plan did not go.
    pub problem: Option<SharedString>,
    /// The agent's to-do list shows whole.
    pub todos_open: bool,
    pub layout: Layout,
    pub pane: Pane,
}

pub(super) struct Fields {
    /// The reason sent with Deny.
    pub reason: Entity<InputState>,
    /// What to change in a plan.
    pub change: Entity<InputState>,
    /// Each question's answer in the person's own words.
    pub others: Vec<Entity<InputState>>,
    _changes: Vec<Subscription>,
}

impl Dock {
    pub fn new(cx: &mut App) -> Dock {
        Dock {
            permissions: PermissionQueue::default(),
            keys: ApprovalKeys::new(cx),
            question: QuestionDraft::default(),
            on_card: None,
            fields: None,
            cleared_for: None,
            refocus: false,
            plan: None,
            sending: None,
            answered: HashSet::new(),
            problem: None,
            todos_open: false,
            layout: Layout::default(),
            pane: Pane::default(),
        }
    }

    /// The request on the card changed, or not: a new one starts the picks again, and a plan gets its Markdown.
    fn follow(&mut self, blocks: &[Block], cx: &mut App) {
        self.permissions.follow(blocks);
        let Some(Block::Approval {
            request_id,
            tool,
            input,
            ..
        }) = self.permissions.current(blocks)
        else {
            self.on_card = None;
            self.plan = None;
            self.keys.gone();
            return;
        };
        if self.on_card.as_ref() != Some(request_id) {
            self.on_card = Some(request_id.clone());
            self.question = QuestionDraft::default();
            self.problem = None;
            // A question takes the composer's place: its number keys work at once.
            self.refocus = tool == QUESTION_TOOL;
            if tool == QUESTION_TOOL || tool == PLAN_TOOL {
                self.keys.gone();
            } else {
                self.keys.shown();
            }
        }
        if tool != PLAN_TOOL {
            self.plan = None;
        } else if self.plan.as_ref().is_none_or(|(id, _)| id != request_id) {
            let body = plan_body(plan_of(input));
            self.plan = Some((request_id.clone(), cx.new(|cx| TextViewState::markdown(&body, cx))));
        }
    }
}

/// The request that waits on the person now.
struct Pending {
    request: String,
    tool: String,
    questions: Vec<Question>,
}

/// An answer to a request.
struct Answer {
    decision: Decision,
    message: Option<String>,
    answers: Option<BTreeMap<String, Vec<String>>>,
    /// The mode the session goes on in: a plan's yes.
    then: Option<PermissionMode>,
}

impl Answer {
    fn of(decision: Decision) -> Answer {
        Answer {
            decision,
            message: None,
            answers: None,
            then: None,
        }
    }

    fn saying(self, message: String) -> Answer {
        let message = Some(message).filter(|message| !message.is_empty());
        Answer { message, ..self }
    }
}

impl CodeSession {
    /// The session's open requests changed, or not.
    pub(super) fn ask(&mut self, asks: Asks, cx: &mut Context<Self>) {
        let asked = !self.asks.blocks.is_empty();
        self.dock.answered.retain(|request| asks.has(request));
        self.asks = asks.without(&self.dock.answered);
        self.dock.follow(&self.asks.blocks, cx);
        self.wants_caret |= asked && self.asks.blocks.is_empty();
    }

    /// Whether a card has the composer's place: a question or a plan.
    pub fn asks_in_composer(&self) -> bool {
        self.pending()
            .is_some_and(|pending| pending.tool == QUESTION_TOOL || pending.tool == PLAN_TOOL)
    }

    /// Whether a permission's card shows, open.
    fn permission_shows(&self) -> bool {
        self.pending().is_some() && !self.asks_in_composer()
    }

    fn pending(&self) -> Option<Pending> {
        match self.dock.permissions.current(&self.asks.blocks)? {
            Block::Approval {
                request_id,
                tool,
                input,
                ..
            } => Some(Pending {
                request: request_id.clone(),
                tool: tool.clone(),
                questions: questions_of(input),
            }),
            _ => None,
        }
    }

    /// Before a frame: makes the fields, clears them for a new question, and puts the keys where a new card wants them.
    pub(super) fn settle_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asks.blocks.is_empty() {
            return;
        }
        if self.dock.fields.is_none() {
            self.dock.fields = Some(Self::fields(window, cx));
        }
        if self.permission_shows() {
            self.focus_permission(window, cx);
        }
        let Some(pending) = self.pending().filter(|pending| pending.tool == QUESTION_TOOL) else {
            return;
        };
        if std::mem::take(&mut self.dock.refocus) {
            let card = self.dock.keys.card.clone();
            window.defer(cx, move |window, cx| window.focus(&card, cx));
        }
        if self.dock.cleared_for.as_deref() == Some(&pending.request) {
            return;
        }
        // Cleared before it is unmasked, so a private answer never flashes in another question.
        for (ix, other) in self.dock.others().into_iter().enumerate() {
            let secret = pending.questions.get(ix).is_some_and(|question| question.secret);
            other.update(cx, |state, cx| {
                state.set_value("", window, cx);
                state.set_masked(secret, window, cx);
            });
        }
        self.dock.cleared_for = Some(pending.request);
    }

    fn fields(window: &mut Window, cx: &mut Context<Self>) -> Fields {
        let mut field =
            |words: &'static str, window: &mut Window| cx.new(|cx| InputState::new(window, cx).placeholder(tr(words)));
        let reason = field("Tell the agent what to do instead (optional)", window);
        let change = field("Tell the agent what to change (optional)", window);
        let others: Vec<_> = (0..QUESTIONS).map(|_| field("Write your answer…", window)).collect();
        let enters = |event: &InputEvent| matches!(event, InputEvent::PressEnter { shift: false, .. });
        let mut changes = vec![
            cx.subscribe_in(&reason, window, move |this, _, event: &InputEvent, window, cx| {
                // Not in the moment after the card appears: that Enter was for the composer.
                if enters(event)
                    && !this.dock.keys.arming(Instant::now())
                    && let Some(pending) = this.pending()
                    && this.dock.permissions.notes_request(&pending.request)
                {
                    this.deny(pending.request, window, cx);
                }
            }),
            cx.subscribe_in(&change, window, move |this, change, event: &InputEvent, _, cx| {
                if enters(event) && !change.read(cx).value().trim().is_empty() {
                    this.plan_act(PlanAct::KeepPlanning, cx);
                }
            }),
        ];
        for (ix, other) in others.iter().enumerate() {
            let on = move |this: &mut Self, _: &_, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>| {
                match event {
                    // Typing an answer of your own picks it.
                    InputEvent::Change => this.pick_own(ix, true, cx),
                    InputEvent::PressEnter { shift: false, .. } => this.question_enter(window, cx),
                    _ => {}
                }
            };
            changes.push(cx.subscribe_in(other, window, on));
        }
        Fields {
            reason,
            change,
            others,
            _changes: changes,
        }
    }

    /// A new permission's Allow takes the keys, unless the person typed in the composer a moment ago.
    fn focus_permission(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dock.permissions.keep_focus {
            self.dock.keys.settle();
            return;
        }
        let Some(typing) = self.dock.keys.take_due() else {
            return;
        };
        self.dock.empty_reason(window, cx);
        if !typing {
            let allow = self.dock.keys.allow.clone();
            window.defer(cx, move |window, cx| window.focus(&allow, cx));
        }
    }

    /// A key pressed in the session, before what has the focus takes it. True: a card took it.
    pub fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return false;
        }
        if self.permission_shows() {
            return self.permission_key(&keystroke.key, window, cx);
        }
        self.question_key(&keystroke.key, window, cx)
    }

    fn permission_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pending) = self.pending() else { return false };
        let keys = &self.dock.keys;
        let reason = self.dock.fields.as_ref().map(|fields| fields.reason.read(cx));
        let focus = if keys.allow.is_focused(window) {
            Focus::Allow
        } else if let Some(reason) = reason.filter(|reason| reason.focus_handle(cx).is_focused(window)) {
            Focus::Reason {
                empty: reason.value().is_empty(),
            }
        } else if keys.card.is_focused(window) || window.focused(cx).is_none() {
            Focus::Card
        } else {
            Focus::Field
        };
        let Some(answer) = answer_key(key, focus, keys.arming(Instant::now()), false) else {
            return false;
        };
        match answer {
            KeyAnswer::Allow => self.allow_visible(pending.request, Decision::Allow, cx),
            KeyAnswer::ClearReason => self.dock.empty_reason(window, cx),
            KeyAnswer::CloseReason => {
                self.dock.permissions.noting = false;
                window.focus(&self.dock.keys.card, cx);
                cx.notify();
            }
            KeyAnswer::CloseMenu | KeyAnswer::Nothing => {}
        }
        true
    }

    /// Whether the agent waits for the person's answer.
    pub fn waits(&self) -> bool {
        !self.asks.blocks.is_empty()
    }

    /// Whether Escape stops the turn: not while a permission's card shows.
    pub fn escape_stops(&self) -> bool {
        !self.permission_shows()
    }

    fn question_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pending) = self.pending().filter(|pending| pending.tool == QUESTION_TOOL) else {
            return false;
        };
        if !self.dock.keys.card.is_focused(window) && window.focused(cx).is_some() {
            return false;
        }
        let values = self.values(&pending.questions, cx);
        let Some(act) = self.dock.question.key(key, &pending.questions, &values) else {
            return false;
        };
        if let Some(act) = act {
            self.question_act(act, window, cx);
        }
        true
    }

    fn question_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending() else { return };
        let values = self.values(&pending.questions, cx);
        if let Some(act) = self.dock.question.enter(&values) {
            self.question_act(act, window, cx);
        }
    }

    /// Each question's answer as picked and typed now.
    pub(super) fn values(&self, questions: &[Question], cx: &App) -> Vec<Vec<String>> {
        let others = self.dock.others();
        self.dock.question.values(questions, |ix| {
            let other = others.get(ix);
            other
                .map(|other| other.read(cx).value().to_string())
                .unwrap_or_default()
        })
    }

    fn pick_own(&mut self, ix: usize, typed: bool, cx: &mut Context<Self>) {
        let question = self.pending().and_then(|pending| pending.questions.into_iter().nth(ix));
        if let Some(question) = question {
            self.dock.question.own(&question, typed);
            cx.notify();
        }
    }

    /// What a click or a key on the question card does.
    pub(super) fn question_act(&mut self, act: QuestionAct, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending() else { return };
        let count = pending.questions.len();
        let step = |this: &mut Self, to: usize| {
            this.dock.question.step = to.min(count);
            this.dock.refocus = true;
        };
        match act {
            QuestionAct::Pick(ix, label) => {
                let Some(question) = pending.questions.get(ix) else {
                    return;
                };
                // One choice goes on by itself. Many wait for Next.
                if self.dock.question.pick(question, label) {
                    return self.question_act(QuestionAct::Next(ix), window, cx);
                }
            }
            QuestionAct::Own(ix) => self.pick_own(ix, false, cx),
            QuestionAct::Write(ix) => {
                if let Some(other) = self.dock.others().get(ix) {
                    other.update(cx, |state, cx| state.focus(window, cx));
                }
            }
            QuestionAct::Step(ix) => step(self, ix),
            QuestionAct::Next(ix) => {
                if let Some(to) = QuestionDraft::next(&self.values(&pending.questions, cx), ix) {
                    step(self, to);
                }
            }
            QuestionAct::Skip => {
                let answer = Answer::of(Decision::Deny).saying(SKIPPED.into());
                self.send_answer(pending.request, answer, cx);
            }
            QuestionAct::Submit => {
                let values = self.values(&pending.questions, cx);
                if values.is_empty() || values.iter().any(Vec::is_empty) {
                    return;
                }
                let receipt = question_receipt(&pending.questions, &values);
                let keys = pending.questions.iter().map(|question| question.key().to_owned());
                let answer = Answer {
                    answers: Some(keys.zip(values).collect()),
                    ..Answer::of(Decision::Allow).saying(receipt)
                };
                self.send_answer(pending.request, answer, cx);
            }
        }
        cx.notify();
    }

    /// What a click on the plan does.
    pub(super) fn plan_act(&mut self, act: PlanAct, cx: &mut Context<Self>) {
        let Some(pending) = self.pending() else { return };
        let answer = match act {
            PlanAct::Implement(mode) => Answer {
                then: Some(mode),
                ..Answer::of(Decision::Allow)
            },
            PlanAct::KeepPlanning => {
                let change = self.dock.fields.as_ref().map(|fields| fields.change.read(cx).value());
                let change = change.unwrap_or_default().trim().to_owned();
                Answer::of(Decision::Deny).saying(change)
            }
            // The browser starts no Code session yet, so the card does not offer it (`cards.rs`).
            PlanAct::Elsewhere => return,
        };
        self.send_answer(pending.request, answer, cx);
    }

    /// What a click on a permission's row or card does.
    pub(super) fn request_act(&mut self, id: &str, act: RequestAct, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            RequestAct::Toggle => self.toggle_permission(id, window, cx),
            RequestAct::Allow => self.allow_visible(id.to_owned(), Decision::Allow, cx),
            RequestAct::AllowSession => self.allow_visible(id.to_owned(), Decision::AllowSession, cx),
            RequestAct::QuickAllow => self.send_answer(id.to_owned(), Answer::of(Decision::Allow), cx),
            RequestAct::QuickDeny => self.send_answer(id.to_owned(), Answer::of(Decision::Deny), cx),
            RequestAct::Deny => self.deny(id.to_owned(), window, cx),
            RequestAct::Reason => {
                if self.dock.permissions.open() != Some(id) {
                    return;
                }
                self.dock.empty_reason(window, cx);
                self.dock.permissions.noting = true;
                self.dock.permissions.keep_focus = true;
                if let Some(fields) = &self.dock.fields {
                    let reason = fields.reason.clone();
                    // It is drawn first: a field that is not in the frame takes no keys.
                    window.defer(cx, move |window, cx| {
                        reason.update(cx, |state, cx| state.focus(window, cx));
                    });
                }
                cx.notify();
            }
            // "Allow always" is not in the protocol: the card does not offer it (`cards.rs`).
            RequestAct::Rules => {}
        }
    }

    fn allow_visible(&mut self, request: String, decision: Decision, cx: &mut Context<Self>) {
        if self.dock.permissions.reveal_before_allow(&request) {
            self.send_answer(request, Answer::of(decision), cx);
        } else {
            cx.notify();
        }
    }

    /// Denies, with the reason typed for this request, if any.
    fn deny(&mut self, request: String, window: &mut Window, cx: &mut Context<Self>) {
        let mut answer = Answer::of(Decision::Deny);
        if self.dock.permissions.notes_request(&request) {
            let reason = self.dock.fields.as_ref().map(|fields| fields.reason.read(cx).value());
            answer = answer.saying(reason.unwrap_or_default().trim().to_owned());
            self.dock.empty_reason(window, cx);
        }
        self.send_answer(request, answer, cx);
    }

    fn toggle_permission(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let queue = &mut self.dock.permissions;
        queue.keep_focus = true;
        queue.select((queue.open() != Some(id)).then(|| id.to_owned()));
        window.focus(&self.dock.keys.card, cx);
        self.dock.empty_reason(window, cx);
        self.dock.follow(&self.asks.blocks, cx);
        cx.notify();
    }

    /// What a click on the tray's header does. `small`: the page is too short for an open card, so it opens over all of
    /// the page.
    pub(super) fn tray_act(&mut self, act: TrayAct, small: bool, window: &mut Window, cx: &mut Context<Self>) {
        let queue = &mut self.dock.permissions;
        if queue.reviewing {
            queue.reviewing = false;
        } else if small || act == TrayAct::Review {
            queue.collapsed = false;
            let first = queue.pending(&self.asks.blocks).first().copied().and_then(tool_request);
            queue.select(first.map(str::to_owned));
            queue.reviewing = small;
            queue.scroll.set_offset(point(px(0.), px(0.)));
        } else {
            queue.collapsed = !queue.collapsed;
        }
        queue.keep_focus = true;
        window.focus(&self.dock.keys.card, cx);
        cx.notify();
    }

    /// Sends an answer. The card stays until the server took it.
    fn send_answer(&mut self, request: String, answer: Answer, cx: &mut Context<Self>) {
        let Some((client, session)) = self.chat.read(cx).client(cx) else {
            return;
        };
        let tool = self.asks.blocks.iter().any(|ask| tool_request(ask) == Some(&request));
        if tool {
            let choices = self.asks.choices(&request);
            match answer.decision {
                Decision::Allow if !choices.allow => return,
                Decision::AllowSession if !choices.session => return,
                _ => {}
            }
        }
        let begins = if tool {
            self.dock.permissions.begin(&self.asks.blocks, &request)
        } else {
            self.dock.sending.replace(request.clone()).is_none()
        };
        if !begins {
            return;
        }
        self.dock.problem = None;
        let args = AnswerSessionPromptArgs {
            session,
            request_id: request.clone(),
            decision: answer.decision,
            message: answer.message,
            answers: answer.answers,
            idempotency_key: Client::new_key(),
        };
        let taken = crate::conversation::change::<AnswerSessionPrompt>(&client, args);
        let chat = self.chat.downgrade();
        cx.spawn(async move |this, cx| {
            let taken = taken.await;
            chat.update(cx, |chat, _| chat.heard(&taken)).ok();
            let taken = match taken {
                Ok(_) => Ok(answer.then),
                // Someone else answered it, or it closed: this card is over too.
                Err(CallError::Refused(error)) if error.code == "prompt_not_open" => Ok(None),
                Err(error) => Err(notice::refused(&error)),
            };
            // The person may have left the session: the answer counts all the same.
            this.update(cx, |this, cx| this.answered(request, tool, taken, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    fn answered(
        &mut self,
        request: String,
        tool: bool,
        taken: Result<Option<PermissionMode>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.dock.sending.as_ref() == Some(&request) {
            self.dock.sending = None;
        }
        if let Ok(then) = &taken {
            if let Some(mode) = *then {
                self.chat.update(cx, |chat, cx| chat.set_mode(mode, cx));
            }
            self.dock.answered.insert(request.clone());
        }
        if tool {
            self.dock.permissions.finish(request, taken.map(|_| ()));
        } else {
            self.dock.problem = taken.err().map(SharedString::from);
        }
        self.ask(self.asks.clone(), cx);
        cx.notify();
    }
}

impl Dock {
    pub fn others(&self) -> Vec<Entity<InputState>> {
        self.fields
            .as_ref()
            .map(|fields| fields.others.clone())
            .unwrap_or_default()
    }

    fn empty_reason(&self, window: &mut Window, cx: &mut App) {
        if let Some(fields) = &self.fields {
            fields.reason.update(cx, |state, cx| state.set_value("", window, cx));
        }
    }
}
