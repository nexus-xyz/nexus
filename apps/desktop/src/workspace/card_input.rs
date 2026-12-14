//! Input shared across the dock's action and session-start cards.
use gpui_kit::{KeyDownEvent, KeyUpEvent, Window};
use nexus_workbench::session_choice::{ChoiceKey, Preference, shortcut};
use std::{cell::Cell, rc::Rc};

pub(super) struct CardInput {
    native: Rc<Cell<bool>>,
    pub(super) presenting: bool,
    enter: bool,
    escape: bool,
}

fn next_draw(window: &Window, flag: Rc<Cell<bool>>) {
    window.before_next_native_draw(move |_, _| flag.set(true));
}

impl CardInput {
    pub(super) fn new(window: &Window) -> Self {
        let native = Rc::default();
        next_draw(window, Rc::clone(&native));
        Self {
            native,
            presenting: false,
            enter: false,
            escape: false,
        }
    }

    // GPUI also draws during key dispatch. Only a native draw presents before input resumes.
    pub(super) fn begin_draw(&mut self, window: &Window) {
        self.presenting = self.native.take();
        if self.presenting {
            next_draw(window, self.native.clone());
        }
    }

    pub(super) fn release(&mut self, event: &KeyUpEvent) {
        match event.keystroke.key.as_str() {
            "enter" => self.enter = false,
            "escape" => self.escape = false,
            _ => {}
        }
    }

    // X11 can deliver repeated downs without setting is_held.
    pub(super) fn answer(&mut self, event: &KeyDownEvent, cx: &mut gpui_kit::App) -> Option<Preference> {
        let mods = event.keystroke.modifiers;
        let choice = shortcut(ChoiceKey {
            key: &event.keystroke.key,
            control: mods.control,
            command: mods.platform,
            alt: mods.alt,
            shift: mods.shift,
            ..Default::default()
        })?;
        cx.stop_propagation();
        let down = if choice == Preference::New {
            &mut self.enter
        } else {
            &mut self.escape
        };
        let repeated = std::mem::replace(down, true);
        (!event.is_held && !repeated).then_some(choice)
    }
}
