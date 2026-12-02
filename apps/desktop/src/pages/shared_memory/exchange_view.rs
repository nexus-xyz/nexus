use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_agent_memory::{Scope, scope_label};
use nexus_workbench::event::SessionAgent;

use super::SharedMemory;
use super::filter::Filter;
use super::view::pill;
use crate::pages::ui;
use crate::palette::Palette;

impl SharedMemory {
    pub(super) fn exchange_controls(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let ready = !self.busy;
        let selected = match &self.filter {
            Filter::Repository(key) => Some(key),
            Filter::All | Filter::Personal => None,
        };
        let checkout = self.snapshot.checkouts.exchange_checkout(&self.snapshot.selection);
        let native = |agent: SessionAgent, importing: bool, cx: &mut Context<Self>| {
            let label = match agent {
                SessionAgent::Claude => "Claude Code",
                _ => "Codex",
            };
            let available = ready
                && match selected {
                    None => true,
                    Some(_) => agent == SessionAgent::Claude && checkout.is_some(),
                };
            ui::button(
                SharedString::from(format!("memory-{importing}-{label}")),
                label,
                palette,
            )
            .debug_selector(move || format!("memory-{importing}-{label}"))
            .when(!available, |button| button.opacity(0.5))
            .on_click(cx.listener(move |this, _, _, cx| {
                if available {
                    this.exchange(agent, importing, cx);
                }
            }))
        };
        let detail = match selected {
            Some(key) => format!(
                "Imports into and exports {}.",
                scope_label(&Scope::Repository(key.clone())).title
            ),
            None => "Imports and exports your shared notes.".into(),
        };
        let controls = ui::group(
            [
                Some(
                    ui::setting_row(
                        "Import from",
                        detail,
                        h_flex()
                            .gap_2()
                            .child(native(SessionAgent::Claude, true, cx))
                            .child(native(SessionAgent::Codex, true, cx)),
                        palette,
                    )
                    .into_any_element(),
                ),
                Some(
                    ui::setting_row(
                        "Export to",
                        "",
                        h_flex()
                            .gap_2()
                            .child(native(SessionAgent::Claude, false, cx))
                            .child(native(SessionAgent::Codex, false, cx))
                            .child(ui::button("memory-markdown", "Markdown", palette).on_click(cx.listener(
                                |this, _, _, cx| {
                                    if !this.busy {
                                        this.export_markdown(false, cx);
                                    }
                                },
                            ))),
                        palette,
                    )
                    .into_any_element(),
                ),
            ],
            palette,
        );
        v_flex().gap_2().child(controls).when_some(selected, |view, key| {
            let paths = self.snapshot.checkouts.for_repo(key);
            match paths.len() {
                0 => view.child(self.choose_folder_button(palette, cx)),
                1 => view,
                _ => {
                    let mut choices = h_flex().gap_2().flex_wrap();
                    for (index, path) in paths.into_iter().enumerate() {
                        let id = format!("memory-checkout-{index}");
                        choices = choices.child(
                            pill(
                                SharedString::from(id.clone()),
                                path.display().to_string(),
                                checkout == Some(path.as_path()),
                                palette,
                            )
                            .debug_selector(move || id.clone())
                            .on_click(cx.listener(move |this, _, _, cx| this.select_repository(path.clone(), cx))),
                        );
                    }
                    view.child(ui::footnote("Choose a checkout for Claude Code or Codex.", palette))
                        .child(choices)
                }
            }
        })
    }

    pub(super) fn choose_folder_button(&self, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        ui::ghost_button("memory-repository", "Choose folder", palette).on_click(cx.listener(|this, _, _, cx| {
            if !this.busy {
                this.browse(cx);
            }
        }))
    }
}
