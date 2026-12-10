//! Add a project's keys: Esc, the computer menu's arrows, the mode shortcuts, the folder list's arrows, Tab's order
//! and Enter on a focused control. The dialog is modal, so it takes every key before the window's shortcuts.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::dialog::*;

impl ProjectDialog {
    /// Consume modal navigation before workspace shortcuts or the agent's Escape handler.
    pub(in crate::workspace) fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let secondary = if cfg!(target_os = "macos") {
            key.modifiers.platform
        } else {
            key.modifiers.control
        };
        let field = self.browser.clone().filter(|browser| {
            self.mode == Mode::Folder && browser.read(cx).input.read(cx).focus_handle(cx).is_focused(window)
        });
        let on_tabs = self.controls[FOLDER_TAB].is_focused(window) || self.controls[CLONE_TAB].is_focused(window);
        if key.key == "escape" {
            if self.computers {
                self.close_computers(cx);
            } else {
                self.close(cx);
            }
            cx.stop_propagation();
        } else if self.computers && matches!(key.key.as_str(), "up" | "down" | "enter") {
            let count = self.servers.len() + 1;
            let cursor = self.cursor;
            match key.key.as_str() {
                "enter" => {
                    let machine = cursor
                        .checked_sub(1)
                        .and_then(|index| self.servers.get(index))
                        .map(|server| server.id.clone());
                    self.choose_computer(machine, window, cx)
                }
                "down" => self.cursor = (cursor + 1) % count,
                _ => self.cursor = (cursor + count - 1) % count,
            }
            self.scroll.scroll_to_item(self.cursor);
            cx.notify();
            cx.stop_propagation();
        } else if secondary && matches!(key.key.as_str(), "1" | "2") {
            self.set_mode(
                if key.key == "1" { Mode::Folder } else { Mode::Clone },
                false,
                window,
                cx,
            );
            cx.stop_propagation();
        } else if field.is_some() && matches!(key.key.as_str(), "up" | "down") {
            let down = key.key == "down";
            if field.is_some_and(|field| field.update(cx, |browser, cx| browser.move_cursor(down, cx))) {
                cx.stop_propagation();
            }
        } else if on_tabs && matches!(key.key.as_str(), "left" | "right") {
            let mode = if key.key == "left" { Mode::Folder } else { Mode::Clone };
            if self.busy(cx) {
                // The mode stays while something runs; the focus still moves to the tab pressed toward.
                self.controls[if mode == Mode::Folder { FOLDER_TAB } else { CLONE_TAB }].focus(window, cx);
            } else {
                self.set_mode(mode, true, window, cx);
            }
            cx.stop_propagation();
        } else if key.key == "tab" {
            if !key.modifiers.shift
                && let Some(field) = &field
                && field.update(cx, |browser, cx| browser.complete(window, cx))
            {
                cx.stop_propagation();
                return;
            }
            let handles = self.tab_order(cx);
            let current = handles.iter().position(|handle| handle.is_focused(window));
            let index = current.map_or(0, |index| {
                if key.modifiers.shift {
                    (index + handles.len() - 1) % handles.len()
                } else {
                    (index + 1) % handles.len()
                }
            });
            handles[index].focus(window, cx);
            cx.stop_propagation();
        } else if key.key == "enter" && !self.busy(cx) {
            if let Some(control) = self.controls.iter().position(|handle| handle.is_focused(window)) {
                match control {
                    COMPUTER => self.toggle_computers(cx),
                    CLOSE | CANCEL => self.close(cx),
                    FOLDER_TAB => self.set_mode(Mode::Folder, false, window, cx),
                    CLONE_TAB => self.set_mode(Mode::Clone, false, window, cx),
                    CHOOSE => self.choose_clone_parent(window, cx),
                    BROWSE => self.browse(window, cx),
                    SUBMIT => self.submit(window, cx),
                    RECOVER => self.recover(cx),
                    _ => {}
                }
                cx.stop_propagation();
            }
        }
    }

    /// Tab's order, as drawn: Close, the mode tabs, the computer, the mode's fields and buttons, Cancel, Add.
    fn tab_order(&self, cx: &App) -> Vec<FocusHandle> {
        let mut handles = vec![self.controls[CLOSE].clone()];
        if self.busy(cx) {
            return handles;
        }
        handles.extend([
            self.controls[FOLDER_TAB].clone(),
            self.controls[CLONE_TAB].clone(),
            self.controls[COMPUTER].clone(),
        ]);
        if self.computers {
            // The menu owns arrows and Enter; Tab leaves it to its trigger.
            return handles;
        }
        if self.recover_shown() {
            handles.push(self.controls[RECOVER].clone());
        }
        let inputs = self.inputs(cx);
        handles.extend(inputs.iter().map(|input| input.read(cx).focus_handle(cx)));
        if self.machine.is_none() && !inputs.is_empty() {
            handles.push(self.controls[if self.mode == Mode::Folder { BROWSE } else { CHOOSE }].clone());
        }
        handles.extend([self.controls[CANCEL].clone(), self.controls[SUBMIT].clone()]);
        handles
    }
}
