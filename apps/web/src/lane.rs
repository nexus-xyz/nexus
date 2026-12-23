//! The conversation's lane in this window: what Settings › Preferences chose of the room beside the sidebar and the side
//! pane, by Desktop's formula (`nexus_desktop_values::chat_width`). `render` measures it once a frame; the chat, a Code
//! session and the composer draw with it.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_settings::chat_width::{Shown, Sliders};
use nexus_desktop_ui::{chat_message, chat_width, frost};
use nexus_desktop_values::chat_width::{ChatWidth, GUTTERS, Preset};

use crate::app::{NexusWeb, narrow};
use crate::shell;

/// The centred column of a conversation, with its gutters.
#[derive(Clone, Copy)]
pub(crate) struct Lane {
    /// The conversation's and the composer's width, without the gutters.
    pub(crate) width: f32,
    gutter: f32,
}

impl Lane {
    /// `window`'s lane at this frame.
    pub(crate) fn of(window: &Window) -> Lane {
        Lane {
            width: chat_width::of(window.window_handle().window_id()).column,
            gutter: gutter(window),
        }
    }

    pub(crate) fn column(self) -> Div {
        v_flex()
            .w_full()
            .max_w(px(self.width + self.gutter * 2.))
            .mx_auto()
            .px(px(self.gutter))
    }
}

/// The room at each side of the column: Desktop's, or less in a narrow window, where the text needs it.
fn gutter(window: &Window) -> f32 {
    if narrow(window) { 16. } else { chat_message::GUTTER }
}

/// The choice this window last drew with, and Settings' sliders while Custom shows.
#[derive(Default)]
pub(crate) struct Width {
    choice: ChatWidth,
    sliders: Option<Sliders>,
}

impl NexusWeb {
    /// Measures this frame's lane, before anything draws with it.
    pub(crate) fn sync_lane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = chat_width::choice(cx);
        let changed = choice != self.lane.choice;
        self.lane.choice = choice;
        let shown = self.shown_width(window, cx);
        chat_width::remember(window.window_handle().window_id(), shown.widths);
        if changed {
            // The lists keep their own width, so they do not lay out their rows again by themselves.
            self.transcript.list.remeasure();
            if let Some(code) = &self.code {
                code.update(cx, |code, _| code.remeasure());
            }
        }
        if !self.settings.open || choice.preset != Preset::Custom {
            self.lane.sliders = None;
        } else if let Some(sliders) = &self.lane.sliders {
            if changed {
                sliders.follow(choice, window, cx);
            }
        } else {
            self.lane.sliders = Some(Sliders::new(choice, Self::on_width_slider, cx));
        }
    }

    pub(crate) fn width_sliders(&self) -> Option<&Sliders> {
        self.lane.sliders.as_ref()
    }

    /// The choice, and what it gives in this window.
    pub(crate) fn shown_width(&self, window: &Window, cx: &App) -> Shown {
        let whole = f32::from(window.viewport_size().width);
        let open = self.sidebar_open(window);
        let sidebar = if open && !narrow(window) {
            shell::sidebar_width(window) + frost::GUTTER
        } else {
            0.
        };
        let side = self
            .side(cx)
            .and_then(|_| shell::side_width(window, open))
            .unwrap_or_default();
        // The formula takes Desktop's gutters off the room. A narrow window has smaller ones.
        let room = whole - sidebar - side + GUTTERS - gutter(window) * 2.;
        Shown {
            choice: chat_width::choice(cx),
            widths: chat_width::in_room(room, cx),
            ch: chat_width::ch(cx),
            window: whole,
            sidebar,
            side,
        }
    }

    /// A slider moves: the page follows it; let go, the choice is kept.
    fn on_width_slider(&mut self, next: ChatWidth, done: bool, cx: &mut Context<Self>) {
        if done {
            self.save_width(next, cx);
        } else {
            chat_width::preview(next, cx);
        }
    }
}
