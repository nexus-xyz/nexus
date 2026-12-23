//! The chat column's width in this window: a share of the room beside the sidebar, the side pane and the
//! page panel, as Settings › Appearance chose (`ui/chat_width.rs`). `render` measures it once a frame from the window's
//! size and the choice, both cheap to read; the chat, a Code session, the new session form and the composer draw with
//! it. Settings' row for the choice is here too.

use gpui_kit::*;
use nexus_desktop_core::chat_width::{ChatWidth, GUTTERS, Preset, STANDARD_PX, Widths};
use nexus_desktop_settings::chat_width::{self, Sliders};

use super::{View, Workspace};
use crate::palette::Palette;

/// The widths at the last frame, the choice and the room they came from, and Settings' sliders while Custom shows.
pub(super) struct ChatColumn {
    choice: ChatWidth,
    widths: Widths,
    room: f32,
    window: f32,
    pub(super) ide_width: Option<f32>,
    pub(super) ide_chat_open: bool,
    sliders: Option<Sliders>,
    /// Why the last change was not saved.
    problem: Option<SharedString>,
}

impl Default for ChatColumn {
    fn default() -> ChatColumn {
        ChatColumn {
            choice: ChatWidth::default(),
            // Until the first frame: Standard's lane.
            widths: Widths {
                column: STANDARD_PX,
                wide: STANDARD_PX,
                composer: STANDARD_PX,
            },
            room: 0.,
            window: 0.,
            ide_width: None,
            ide_chat_open: true,
            sliders: None,
            problem: None,
        }
    }
}

impl Workspace {
    /// The width the main area has: the window's, less the sidebar and the docked side pane when open. A drawer floats
    /// over the session and leaves it its room.
    fn chat_room(&self, window: &Window, cx: &App) -> f32 {
        if self.ide_active() {
            return self.ide_chat_width(window, cx);
        }
        let mut room = f32::from(window.viewport_size().width);
        if self.panel {
            return room;
        }
        if self.sidebar.open {
            room -= self.sidebar_room();
        }
        room - self.side_room(window)
    }

    /// Measure this frame's widths. A new choice keeps the lists' width, so they lay out their rows again; a new room
    /// changes their width, and they do so by themselves.
    pub(super) fn sync_chat_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = crate::chat_width::choice(cx);
        let room = self.chat_room(window, cx);
        let widths = crate::chat_width::in_room(room, cx);
        let changed = choice != self.chat_column.choice;
        if changed {
            self.chat_list.list.remeasure();
            if let View::Code(view) = &self.view {
                view.list.remeasure();
            }
        }
        if widths != self.chat_column.widths {
            crate::chat_width::remember(window.window_handle().window_id(), widths);
        }
        self.chat_column.choice = choice;
        self.chat_column.widths = widths;
        self.chat_column.room = room;
        self.chat_column.window = f32::from(window.viewport_size().width);
        self.sync_sliders(changed, window, cx);
    }

    /// Custom's sliders exist while Settings › Appearance shows them, and follow a choice made elsewhere.
    fn sync_sliders(&mut self, changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let shown = matches!(self.view, View::Settings(section)
                if section.dest() == super::settings_registry::Dest::Preferences)
            && self.chat_column.choice.preset == Preset::Custom;
        if !shown {
            self.chat_column.sliders = None;
            return;
        }
        let choice = self.chat_column.choice;
        match &self.chat_column.sliders {
            Some(sliders) if changed => sliders.follow(choice, window, cx),
            Some(_) => {}
            None => self.chat_column.sliders = Some(Sliders::new(choice, Self::on_custom_slider, cx)),
        }
    }

    /// A slider moves: every window follows it; let go, the choice is saved.
    fn on_custom_slider(&mut self, next: ChatWidth, done: bool, cx: &mut Context<Self>) {
        if done {
            self.save_chat_width(next, cx);
        } else {
            crate::chat_width::preview(next, cx);
        }
    }

    fn save_chat_width(&mut self, next: ChatWidth, cx: &mut Context<Self>) {
        self.chat_column.problem = crate::chat_width::set(next, cx).err().map(SharedString::from);
        cx.notify();
    }

    /// The conversation's column with its 24px gutters.
    pub(super) fn column_width(&self) -> f32 {
        self.chat_column.widths.column + GUTTERS
    }

    /// The composer's column with its 24px gutters.
    pub(super) fn composer_width(&self) -> f32 {
        self.chat_column.widths.composer + GUTTERS
    }

    /// The window's width at the last frame.
    pub(super) fn window_width(&self) -> f32 {
        self.chat_column.window
    }

    /// The widths at the last frame, without the gutters.
    pub(super) fn chat_widths(&self) -> Widths {
        self.chat_column.widths
    }

    /// Settings › Appearance's "Conversation width" (`nexus_desktop_settings::chat_width`).
    pub(super) fn render_chat_width(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let column = &self.chat_column;
        let sidebar = if self.sidebar.open { self.sidebar_room() } else { 0. };
        let shown = chat_width::Shown {
            choice: column.choice,
            widths: column.widths,
            ch: crate::chat_width::ch(cx),
            window: column.window,
            sidebar,
            side: column.window - column.room - sidebar,
        };
        let locked = (!crate::desktop_settings::writable()).then_some(crate::desktop_settings::READ_ONLY);
        let pick = cx.listener(|this, next: &ChatWidth, _, cx| this.save_chat_width(*next, cx));
        chat_width::render(
            &shown,
            column.sliders.as_ref(),
            locked,
            column.problem.clone(),
            palette,
            move |next, window, cx| pick(&next, window, cx),
        )
    }
}
