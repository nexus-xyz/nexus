//! An agent's request to run a Confirm-tier app action (delete a session), shown as a card over the composer of the
//! session that asked. The app's `action_card.rs` draws it and sends the answers.

use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

/// The session and request shown together on a confirmation card.
#[derive(PartialEq, Eq)]
pub struct ActionTarget {
    pub session: String,
    pub request: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnswerState {
    AwaitingFrame,
    Ready,
    Sending,
}

/// The card's state: the request it shows, its focus, and whether an answer is on its way.
pub struct ActionCard {
    /// A new handle for each change, even when a previous request returns.
    pub target: Option<Rc<ActionTarget>>,
    pub focus: FocusHandle,
    state: Rc<Cell<AnswerState>>,
}

impl ActionCard {
    pub fn new(cx: &mut App) -> Self {
        Self {
            target: None,
            focus: cx.focus_handle(),
            state: Rc::new(Cell::new(AnswerState::AwaitingFrame)),
        }
    }

    /// Shows `target`, the open session's oldest: a new one takes the focus when `take_focus`. Answers true when the
    /// card held the focus and has nothing left to show, so the composer should get it back.
    pub fn follow(
        &mut self,
        target: Option<ActionTarget>,
        take_focus: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.target.as_deref() == target.as_ref() {
            return false;
        }
        let restore_focus = target.is_none() && self.focus.contains_focused(window, cx);
        self.target = target.map(Rc::new);
        if self.target.is_some() {
            // GPUI can redraw a dirty window during key dispatch. That key belongs to the previous frame.
            self.state = Rc::new(Cell::new(AnswerState::AwaitingFrame));
            let state = self.state.clone();
            window.on_next_frame(move |_, _| state.set(AnswerState::Ready));
            if take_focus {
                self.focus.focus(window, cx);
            }
        }
        restore_focus
    }

    fn shows(&self, target: &Rc<ActionTarget>) -> bool {
        self.target.as_ref().is_some_and(|current| Rc::ptr_eq(current, target))
    }

    pub fn sending(&self) -> bool {
        self.target.is_some() && self.state.get() == AnswerState::Sending
    }

    pub fn send(&self, target: &Rc<ActionTarget>) -> bool {
        if !self.shows(target) || self.state.get() != AnswerState::Ready {
            return false;
        }
        self.state.set(AnswerState::Sending);
        true
    }

    pub fn sent(&self, target: &Rc<ActionTarget>) {
        if self.shows(target) && self.sending() {
            self.state.set(AnswerState::Ready);
        }
    }
}
