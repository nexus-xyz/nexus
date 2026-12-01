//! The Overview's "Background commands": the commands an agent left running, under a head that counts them. Past
//! `model::COMMANDS_SHOWN` the rest fold under "N more commands", as Side chats fold under "All side chats", so a
//! session with many dev servers and watchers keeps its pull request and facts in view.
use super::*;
use crate::palette::Palette;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;

impl Workspace {
    pub(super) fn render_background_commands(
        &self,
        commands: &[&AgentNode],
        state: &AgentsTool,
        p: Palette,
        fit: rows::Fit,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if commands.is_empty() {
            return None;
        }
        let shown = model::shown_commands(commands, state.show_all_commands, state.cursor.as_deref());
        let count = commands.len();
        let mut section = v_flex()
            .id("background-commands")
            .debug_selector(|| "background-commands".into())
            .w_full()
            .min_w(px(0.))
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(28.))
                    .gap_2()
                    .text_size(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.faint)
                            .child("Background commands"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_features(rows::tabular())
                            .text_color(p.muted)
                            .child(format!("{count} running")),
                    ),
            );
        for node in &shown.shown {
            section = section.child(self.command_row(node, state, p, fit, cx));
        }
        if shown.hidden > 0 || (state.show_all_commands && count > model::COMMANDS_SHOWN) {
            section = section.child(
                h_flex()
                    .id("all-background-commands")
                    .debug_selector(|| "all-background-commands".into())
                    .h(px(28.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .text_xs()
                    .text_color(p.faint)
                    .cursor_pointer()
                    .hover(|style| style.text_color(p.foreground))
                    .child(if state.show_all_commands {
                        "Fewer commands".to_string()
                    } else {
                        format!("{} more {}", shown.hidden, plural(shown.hidden))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = &mut this.side.agents {
                            state.show_all_commands = !state.show_all_commands;
                        }
                        cx.notify();
                    })),
            );
        }
        Some(section.into_any_element())
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "command" } else { "commands" }
}
