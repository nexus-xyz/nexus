//! The state of a Code session's dock, the place under its transcript (the Nexus app's `session.tsx`): a question's
//! picks and fields, the plan waiting for an answer, the tool requests, the secret card, a queued edit and the open
//! menu. The app makes its fields and their subscriptions, draws it and answers (`workspace/code_dock.rs`).

use std::collections::HashSet;

use gpui_kit::component::input::InputState;
use gpui_kit::component::text::TextViewState;
use gpui_kit::*;
use nexus_desktop_models::agent_questions::{PLAN_TOOL, QUESTION_TOOL, plan_of};
use nexus_desktop_sessions::code::Block;
use nexus_desktop_transcript::prompts::{plan::plan_body, question::QuestionDraft};

/// A plan's title, and how many questions one request carries, at their old path.
pub use nexus_desktop_transcript::prompts::{plan::plan_title, question::QUESTIONS};

/// The dock's menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// The approval's "Always allow" rules.
    Always,
    /// The session's model.
    Model,
    /// The session's effort, with Fast at its foot.
    Effort,
    /// The session's permission mode.
    Mode,
}

/// A row of the composer's queue, by its message: one sent into the running turn, or one queued behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueRow {
    Sent(i64),
    Queued(i64),
}

/// The dock's own state, kept with the open session: the text fields, a question's picks, the open menu.
pub struct Dock {
    pub tray_layout: nexus_desktop_command_tray::Layout,
    /// The reason sent with Deny.
    pub reason: Entity<InputState>,
    /// What to change in a plan, sent with No, keep planning.
    pub change: Entity<InputState>,
    /// Each question's answer of your own, by the question's place.
    pub others: Vec<Entity<InputState>>,
    /// The question request whose fields have been cleared and masked.
    pub questions_for: Option<String>,
    /// The queued message being rewritten in the composer: the queue holds while it is (`queued_edit.rs`).
    pub queued_edit: Option<crate::queued_edit::QueuedEdit>,
    /// The queued message whose rewrite was just saved: its row's new words fade in (`motion::fade_in`).
    pub fresh: Option<i64>,
    /// Queued messages sent now or taken back whose request has not answered: a second press does nothing. Any answer
    /// clears them (the app's `queue_actions.rs`).
    pub acting: HashSet<i64>,
    /// The queue's row under the pointer: it opens to its whole message (`dock_pieces::queue_text`).
    pub hovered: Option<QueueRow>,
    /// Nexus commands typed during the turn, in order: they run when it ends (the app's `slash.rs`).
    pub commands: Vec<nexus_desktop_models::slash::QueuedCommand>,
    /// The answers picked to the agent's questions, and the question on the card.
    pub question: QuestionDraft,
    /// The request the picks are for: another request starts them again.
    pub draft_for: Option<String>,
    /// The step changed: the keys go back to the card, off the field the last step hid.
    pub refocus: bool,
    pub permissions: crate::permission_queue::PermissionQueue,
    /// The plan waiting for an answer, as Markdown: its request and its view.
    pub plan: Option<(String, Entity<TextViewState>)>,
    /// The plan bar above the composer shows its whole list.
    pub todos_open: bool,
    pub menu: Option<Menu>,
    pub update_refusal: Option<SharedString>,
    /// The agent's request for a secret (`secret_card.rs`).
    pub secret: crate::secret_card::SecretCard,
    /// The keys that answer a tool approval (`approval_keys.rs`).
    pub keys: crate::approval_keys::ApprovalKeys,
    /// The fields' subscriptions, made by the app.
    pub _subscriptions: Vec<Subscription>,
}

impl Dock {
    /// A dock around the fields the app made and listens to.
    pub fn new(
        reason: Entity<InputState>,
        change: Entity<InputState>,
        others: Vec<Entity<InputState>>,
        secret: crate::secret_card::SecretCard,
        keys: crate::approval_keys::ApprovalKeys,
        subscriptions: Vec<Subscription>,
    ) -> Dock {
        Dock {
            tray_layout: nexus_desktop_command_tray::Layout::default(),
            reason,
            change,
            others,
            questions_for: None,
            queued_edit: None,
            fresh: None,
            acting: HashSet::new(),
            hovered: None,
            commands: Vec::new(),
            question: QuestionDraft::default(),
            draft_for: None,
            refocus: false,
            permissions: Default::default(),
            plan: None,
            todos_open: false,
            menu: None,
            update_refusal: None,
            secret,
            keys,
            _subscriptions: subscriptions,
        }
    }

    /// The machine-queued message being rewritten, if one is.
    pub fn rewriting(&self) -> Option<i64> {
        self.queued_edit.as_ref().and_then(|edit| edit.seq())
    }

    /// The message still on this computer being rewritten, if one is, with its queue.
    pub fn rewriting_waiting(&self) -> Option<(u64, crate::queued_edit::WaitingPlace)> {
        self.queued_edit.as_ref().and_then(|edit| edit.waiting())
    }

    /// Follow the request the session waits on: a new one starts the picks again, and a plan gets its Markdown view.
    pub fn follow(&mut self, pending: Option<&Block>, cx: &mut App) {
        let Some(Block::Approval {
            request_id,
            tool,
            input,
            ..
        }) = pending
        else {
            self.draft_for = None;
            self.plan = None;
            self.keys.gone();
            return;
        };
        if self.draft_for.as_ref() != Some(request_id) {
            self.draft_for = Some(request_id.clone());
            self.question = QuestionDraft::default();
            self.menu = None;
            // A question replaces the composer: the card takes the keys, so its number keys work at once.
            self.refocus = tool == QUESTION_TOOL;
            if tool != QUESTION_TOOL && tool != PLAN_TOOL {
                self.keys.shown();
            } else {
                self.keys.gone();
            }
        }
        if tool == PLAN_TOOL {
            if self.plan.as_ref().is_none_or(|(id, _)| id != request_id) {
                let body = plan_body(plan_of(input));
                self.plan = Some((request_id.clone(), cx.new(|cx| TextViewState::markdown(&body, cx))));
            }
        } else {
            self.plan = None;
        }
    }
}
