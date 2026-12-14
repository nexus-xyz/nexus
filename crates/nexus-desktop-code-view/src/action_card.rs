//! Answers for confirmation and linked-session cards in the dock.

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
    Pressed,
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

    /// Return focus to the composer only when the focused card disappears.
    pub fn follow(
        &mut self,
        target: Option<ActionTarget>,
        presenting: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let changed = self.target.as_deref() != target.as_ref();
        if changed {
            self.target = target.map(Rc::new);
            self.state = Rc::new(Cell::new(AnswerState::AwaitingFrame));
            if self.target.is_none() {
                return self.focus.contains_focused(window, cx);
            }
            self.focus.focus(window, cx);
            if !presenting {
                // A draw inside key dispatch does not present. Request a native draw to arm this card.
                window.on_next_frame(|window, _| window.refresh());
            }
        }
        if presenting && self.state.get() == AnswerState::AwaitingFrame {
            self.state.set(AnswerState::Ready);
        }
        false
    }

    /// GPUI matches down and up on the same button. Keep the readiness at mouse-down as well.
    pub fn bind(
        &self,
        button: Stateful<Div>,
        answer: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let pressed = self.state.clone();
        let released = pressed.clone();
        button
            .on_mouse_down(MouseButton::Left, move |event, _, _| {
                if matches!(pressed.get(), AnswerState::Ready | AnswerState::Pressed) {
                    pressed.set(if event.click_count == 1 {
                        AnswerState::Pressed
                    } else {
                        AnswerState::Ready
                    });
                }
            })
            .on_click(move |event, window, cx| {
                if let ClickEvent::Mouse(click) = event {
                    if released.get() != AnswerState::Pressed {
                        return;
                    }
                    released.set(AnswerState::Ready);
                    if click.down.click_count != 1 || click.up.click_count != 1 {
                        return;
                    }
                }
                answer(event, window, cx);
            })
    }

    pub fn shows(&self, target: &Rc<ActionTarget>) -> bool {
        self.target.as_ref().is_some_and(|current| Rc::ptr_eq(current, target))
    }

    pub fn sending(&self) -> bool {
        self.target.is_some() && self.state.get() == AnswerState::Sending
    }

    pub fn send(&self, target: &Rc<ActionTarget>) -> bool {
        if !self.shows(target) || !matches!(self.state.get(), AnswerState::Ready | AnswerState::Pressed) {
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
