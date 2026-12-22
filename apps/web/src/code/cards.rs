//! What is under an open Code session's transcript: what its machine does, the agent's to-do list, and the composer.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_command_tray::{Layout, Pane};
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::todo_bar::todo_bar;
use nexus_desktop_ui::composer_parts::{HALO_WIDTH, halo_room};
use nexus_desktop_ui::foot_fade;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{frost, motion, tokens};

use super::CodeSession;
use crate::chat::column;

/// Desktop's words while a session's machine comes up (`nexus-desktop-sessions/src/cloud/words.rs`).
const STARTING: &str = "Starting a machine";
/// The server says that the machine does not answer. It says the same of one that sleeps.
const UNREACHABLE: &str = "Can’t reach this session’s machine. It may be asleep.";
/// The room under the dock.
const FOOT: f32 = 28.;

/// The state of the place under the transcript.
#[derive(Default)]
pub(super) struct Dock {
    /// The agent's to-do list shows whole.
    pub todos_open: bool,
    pub layout: Layout,
    pub pane: Pane,
}

impl CodeSession {
    /// The session, with `composer` in its dock.
    pub fn page(
        &mut self,
        composer: AnyElement,
        gutter: Pixels,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let transcript = self.transcript(gutter, palette, cx);
        let dock = self.render_dock(composer, gutter, palette, cx);
        v_flex()
            .relative()
            .size_full()
            .min_h(px(0.))
            .child(self.dock.pane.measure(cx))
            .child(transcript)
            .child(dock)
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
        let main = div().relative().child(self.dock.layout.measure_composer(cx)).child(
            v_flex()
                .w_full()
                .gap(px(8.))
                .children(self.render_plan_bar(palette, cx))
                .child(composer),
        );
        let place = div().id("code-dock").min_h(px(0.));
        // A scroll box cuts the composer's soft shadow, so the dock is one only while it must scroll.
        let place = if self.dock.layout.primary_scrolls(&self.dock.pane, 0) {
            let limit = self.dock.layout.primary_limit(&self.dock.pane, 0) + 2. * HALO_WIDTH;
            halo_room(place.max_h(px(limit)).overflow_y_scroll())
        } else {
            place
        };
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .child(foot_fade::mark(foot_fade::foot(&frost::Look::now(&palette), false)))
            .child(
                column(gutter)
                    .pb(px(FOOT))
                    .child(v_flex().w_full().gap(px(8.)).children(notice).child(place.child(main))),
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
        self.chat.read(cx).is_unreachable().then(|| {
            h_flex()
                .debug_selector(|| "machine-unreachable".into())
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
                .child(Icon::new(Lucide::Moon).size(px(14.)).text_color(palette.icon))
                .child(div().flex_1().min_w(px(0.)).child(tr(UNREACHABLE)))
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
}
