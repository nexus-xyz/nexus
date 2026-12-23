//! "New sessions run": where a Gateway project's new sessions run, as a segmented control. This computer offers the
//! cloud and this computer, and the server they run on when it is one; Servers offers the picked server too (design
//! `pag_CAq2QUD3PExg`). The window keeps the choice (`project_settings_here.rs`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::glyph;
use super::super::project_settings_here::{Here, RunAt, RunsHere};
use super::ProjectPage;
use super::general::{section, section_head};
use crate::palette::Palette;

/// One side of the control.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RunOption {
    pub at: RunAt,
    pub label: String,
    pub enabled: bool,
}

/// The control's sides, in order: the cloud, this computer, then the server when one is offered.
pub(super) fn run_options(runs: &RunsHere) -> Vec<RunOption> {
    let mut options = vec![
        RunOption {
            at: RunAt::Cloud,
            label: "In the cloud".into(),
            enabled: runs.blocked.is_none(),
        },
        RunOption {
            at: RunAt::Here,
            label: "On this computer".into(),
            enabled: true,
        },
    ];
    if let Some((id, name)) = &runs.server {
        options.push(RunOption {
            at: RunAt::Server(id.clone()),
            label: format!("On {name}"),
            enabled: true,
        });
    }
    options
}

/// The side a key moves to from `at`: the arrows go to the next one that can be picked, Space and Enter wrap round.
pub(super) fn run_key(options: &[RunOption], at: &RunAt, key: &str) -> Option<RunAt> {
    let now = options.iter().position(|option| &option.at == at)?;
    let pickable = |ix: usize| {
        options
            .get(ix)
            .filter(|option| option.enabled)
            .map(|option| option.at.clone())
    };
    match key {
        "left" => (0..now).rev().find_map(pickable),
        "right" => (now + 1..options.len()).find_map(pickable),
        "space" | "enter" => (1..options.len()).find_map(|step| pickable((now + step) % options.len())),
        _ => None,
    }
}

impl ProjectPage {
    /// The control, with element ids under `key` (`project-here-runs` on This computer).
    pub(super) fn render_runs(
        &self,
        runs: RunsHere,
        key: &'static str,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = self.gateway_id().unwrap_or_default().to_string();
        let options = run_options(&runs);
        let sides: Vec<_> = options
            .iter()
            .map(|option| {
                let slug = match &option.at {
                    RunAt::Cloud => "cloud",
                    RunAt::Here => "here",
                    RunAt::Server(_) => "server",
                };
                let element = format!("{key}-{slug}");
                let on = option.at == runs.at;
                let icon = match &option.at {
                    RunAt::Cloud => Lucide::Cloud,
                    RunAt::Here => Lucide::Laptop,
                    RunAt::Server(_) => Lucide::Server,
                };
                let enabled = option.enabled;
                let (at, id) = (option.at.clone(), id.clone());
                h_flex()
                    .id(SharedString::from(element.clone()))
                    .debug_selector(move || if on { format!("{element}-on") } else { element.clone() })
                    .h(px(30.))
                    .px(px(12.))
                    .gap(px(6.))
                    .rounded_full()
                    .text_size(px(12.5))
                    .when(on, |side| {
                        side.bg(palette.raised)
                            .border_1()
                            .border_color(palette.border)
                            .text_color(palette.strong)
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!on, |side| side.text_color(palette.muted))
                    .when(!enabled, |side| side.opacity(0.4))
                    .when(enabled && !on, |side| {
                        side.cursor_pointer()
                            .hover(|style| style.text_color(palette.foreground))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let (id, at) = (id.clone(), at.clone());
                                this.here_do(window, cx, move |workspace, _, _, _, cx| {
                                    Here::set_runs(workspace, &id, at, cx)
                                });
                            }))
                    })
                    .child(glyph(icon, if on { palette.foreground } else { palette.icon }).size(px(14.)))
                    .child(option.label.clone())
            })
            .collect();
        // The keyboard changes it once it has the focus (Runs on's Set default… gives it on This computer).
        let now = runs.at.clone();
        let on_key = cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let Some(at) = run_key(&options, &now, event.keystroke.key.as_str()) else {
                return;
            };
            cx.stop_propagation();
            let id = id.clone();
            this.here_do(window, cx, move |workspace, _, _, _, cx| {
                Here::set_runs(workspace, &id, at, cx)
            });
        });
        let segmented = h_flex()
            .id(key)
            .debug_selector(move || key.into())
            .when(key == "project-here-runs", |control| {
                control.track_focus(&self.runs_focus)
            })
            .on_key_down(on_key)
            .focus(|style| style.shadow(vec![palette.focus_ring_inside()]))
            .p(px(2.))
            .gap(px(2.))
            .rounded_full()
            .bg(palette.hover)
            .children(sides);
        section(
            section_head("New sessions run", None, None, palette),
            None,
            v_flex()
                .items_start()
                .child(segmented)
                .children(runs.blocked.map(|why| {
                    div()
                        .mt(px(8.))
                        .text_size(px(12.5))
                        .text_color(palette.muted)
                        .child(why)
                })),
            palette,
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings GPUI's `test` macro in over the standard one.
    use super::{RunAt, RunsHere, run_key, run_options};
    use core::prelude::v1::test;

    fn runs(at: RunAt, server: bool, blocked: bool) -> RunsHere {
        RunsHere {
            at,
            server: server.then(|| ("devbox".into(), "devbox".into())),
            blocked: blocked.then_some("Nexus can't be reached"),
        }
    }

    #[test]
    fn a_server_is_a_third_side_only_when_one_is_offered() {
        let labels = |runs: &RunsHere| {
            run_options(runs)
                .into_iter()
                .map(|option| option.label)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&runs(RunAt::Here, false, false)),
            ["In the cloud", "On this computer"]
        );
        assert_eq!(
            labels(&runs(RunAt::Here, true, false)),
            ["In the cloud", "On this computer", "On devbox"]
        );
    }

    #[test]
    fn the_keys_skip_the_cloud_while_it_can_t_be_picked() {
        let open = run_options(&runs(RunAt::Here, true, false));
        assert_eq!(run_key(&open, &RunAt::Here, "left"), Some(RunAt::Cloud));
        assert_eq!(
            run_key(&open, &RunAt::Here, "right"),
            Some(RunAt::Server("devbox".into()))
        );
        assert_eq!(
            run_key(&open, &RunAt::Server("devbox".into()), "enter"),
            Some(RunAt::Cloud)
        );
        let blocked = run_options(&runs(RunAt::Here, true, true));
        assert_eq!(run_key(&blocked, &RunAt::Here, "left"), None);
        assert_eq!(
            run_key(&blocked, &RunAt::Server("devbox".into()), "space"),
            Some(RunAt::Here)
        );
    }
}
