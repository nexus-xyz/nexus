//! Session facts read from the same summary as the crew, in a dock pinned to the bottom of the Overview: a hairline
//! over three folds. Closed, each fold is one 28 px row; open, the dock grows up to [`DOCK_MAX`] of the tab and scrolls
//! on its own, so the agents above keep the rest.
use super::*;
use crate::motion::TweenExt as _;
use crate::palette::Palette;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;

/// The most of the Overview's height the open folds take. Past it the dock scrolls.
pub(super) const DOCK_MAX: f32 = 0.6;
/// A fold's details start under its label: the head's inset, chevron and gap.
const DETAILS_INSET: f32 = 30.;

impl Workspace {
    /// The facts dock, once the session's summary is read.
    pub(super) fn render_agent_facts(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        use super::{context_fold, fact_parts};
        use crate::ui::format::{compact_caps, share_percent, usd_rounded_cents};
        use crate::workspace::code_title::code_meter::permissions;
        let state = self.side.agents.as_ref()?;
        let summary = state.summary.as_ref()?;
        let mut body = v_flex()
            .id("agents-facts")
            .debug_selector(|| "agents-facts".into())
            .flex_none()
            .w_full()
            .max_h(relative(DOCK_MAX))
            .overflow_y_scroll()
            .border_t_1()
            .border_color(p.border)
            .px_2()
            .pt_1()
            .pb_2()
            .text_size(px(12.5))
            .text_color(p.foreground);
        if let Some((used, capacity)) = summary
            .context_tokens
            .zip(summary.context_window)
            .filter(|(_, size)| *size > 0)
        {
            // How full in the head (the gauge) and the headline; what fills it in the bar and its legend.
            let full = context_fold::fullness(used, capacity);
            let percent = (full * 100.).round() as i64;
            let tone = if context_fold::near_full(full) {
                p.warning
            } else {
                p.muted
            };
            let mut lines: Vec<AnyElement> = vec![
                fact_parts::headline(
                    compact_caps(used),
                    format!("of {} tokens", compact_caps(capacity)),
                    Some((format!("{percent}% full"), tone)),
                    p,
                )
                .into_any_element(),
            ];
            if let View::Code(view) = &self.view
                && view.id == state.id
                && view.loaded
            {
                let slices = context_fold::slices(view.context_estimate.parts(used));
                let color = |hue| match hue {
                    context_fold::Hue::Overhead => p.faint,
                    context_fold::Hue::Route(n) => Palette::route(n),
                };
                let bar: Vec<_> = slices.iter().map(|slice| (slice.share, color(slice.hue))).collect();
                lines.push(fact_parts::split_bar("context-split", &bar, p).into_any_element());
                lines.push(
                    v_flex()
                        .w_full()
                        .children(slices.into_iter().map(|slice| {
                            fact_parts::legend_row(
                                color(slice.hue),
                                slice.label,
                                compact_caps(slice.tokens),
                                share_percent(slice.share.into()),
                                p,
                            )
                        }))
                        .into_any_element(),
                );
                lines.push(
                    fact_parts::hint(
                        if view.more {
                            "Estimated from loaded history. Load older messages for more detail."
                        } else if view.context_estimate.since_compaction {
                            "Estimated since the last compaction or clear."
                        } else {
                            "Estimated from this session's messages and tool calls."
                        },
                        p,
                    )
                    .into_any_element(),
                );
            }
            let summary = h_flex()
                .gap_2()
                .child(crate::workspace::new_code::usage_donut(
                    Some(percent),
                    context_fold::near_full(full),
                    p,
                ))
                .child(
                    div()
                        .font_features(super::rows::tabular())
                        .text_color(if context_fold::near_full(full) {
                            p.warning
                        } else {
                            p.faint
                        })
                        .child(format!("{percent}%")),
                );
            body = body.child(self.agent_fact("Context", summary.into_any_element(), None, lines, p, cx));
        }
        let project = self.projects.iter().find(|project| project.id == summary.project_id);
        let remote = crate::machines::get().machine_of(&state.id);
        let remote_project = remote.as_ref().and_then(|machine| {
            crate::machines::get()
                .projects_on(machine)
                .into_iter()
                .find(|project| project.id == summary.project_id)
        });
        let name = remote_project
            .as_ref()
            .map(|project| project.name.clone())
            .or_else(|| project.map(|project| project.name.clone()))
            .unwrap_or_default();
        let computer = remote
            .map(|id| {
                crate::machines::get()
                    .servers()
                    .into_iter()
                    .find(|server| server.id == id)
                    .map(|server| server.name)
                    .unwrap_or_else(|| "Remote server".into())
            })
            .unwrap_or_else(|| "This computer".into());
        let folder = summary
            .worktree
            .as_ref()
            .map(|worktree| worktree.path.clone())
            .or_else(|| remote_project.as_ref().map(|project| project.path.clone()))
            .unwrap_or_else(|| self.agents_folder_label(cx));
        let branch = summary
            .worktree
            .as_ref()
            .map(|worktree| worktree.branch.clone())
            .or_else(|| remote_project.as_ref().and_then(|project| project.branch.clone()))
            .or_else(|| project.and_then(|project| project.branch.clone()));
        let (services, ports) = state.crew.as_ref().map(environment::live_services).unwrap_or_default();
        let payer = environment::payer(summary.via, summary.agent);
        let mut lines: Vec<AnyElement> = environment::environment_lines(&environment::Environment {
            computer: &computer,
            folder: &folder,
            branch: branch.as_deref(),
            removed: summary.worktree.as_ref().is_some_and(|worktree| worktree.removed),
            services: &services,
            ports: &ports,
            payer: &payer,
        })
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect();
        if let Some(url) = summary
            .worktree
            .as_ref()
            .and_then(|worktree| worktree.pull_request.clone())
        {
            lines.push(
                div()
                    .id("agents-pull-request")
                    .text_color(p.strong)
                    .cursor_pointer()
                    .child("Pull request ↗")
                    .on_click(move |_, _, cx| crate::external_link::open(&url, cx))
                    .into_any_element(),
            );
        }
        let name = div().truncate().child(name).into_any_element();
        body = body.child(self.agent_fact("Environment", name, None, lines, p, cx));
        let lines: Vec<AnyElement> = vec![
            format!("Model · {}", summary.model.as_deref().unwrap_or("Organization default")).into_any_element(),
            format!(
                "Effort · {}",
                summary.effort.map_or("Default", |effort| effort.as_str())
            )
            .into_any_element(),
            format!("Permissions · {}", permissions(summary.agent, summary.permission_mode)).into_any_element(),
            div()
                .text_color(p.faint)
                .child(if summary.via == nexus_workbench::event::Via::Subscription {
                    if summary.agent.configured_provider().is_some() {
                        "Model calls use the agent's configured provider."
                    } else {
                        "Your plan pays for model calls; this is the agent's estimate."
                    }
                } else {
                    "Reported by the agent. Gateway billing is in Usage."
                })
                .into_any_element(),
            div()
                .id("agents-connection")
                .cursor_pointer()
                .text_color(p.strong)
                .child("Connection details ↗")
                .on_click(cx.listener(|this, _, window, cx| this.show_connection(window, cx)))
                .into_any_element(),
        ];
        body = body.child(
            self.agent_fact(
                "Session",
                div()
                    .truncate()
                    .child(format!(
                        "{} · {}",
                        crew_fold::agent_name(summary.agent),
                        usd_rounded_cents(summary.cost_usd)
                    ))
                    .into_any_element(),
                // The cost's split by who spent it, under the one place the total shows.
                self.cost_bar(summary.cost_usd, p),
                lines,
                p,
                cx,
            ),
        );
        Some(body.into_any_element())
    }

    /// One fact: its heading, what always shows under it (the session's cost split), and its details, which unfold
    /// and fold on the fold's curve (`motion::reveal`) rather than appearing in one frame. The details are built while
    /// folded too, so folding fades them out instead of dropping them. They start under the label, not the chevron.
    fn agent_fact(
        &self,
        label: &'static str,
        value: AnyElement,
        under: Option<AnyElement>,
        lines: Vec<AnyElement>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self
            .side
            .agents
            .as_ref()
            .is_some_and(|state| state.facts_open.contains(label));
        let inset = |part: Div| part.w_full().pl(px(DETAILS_INSET)).pr_2();
        v_flex()
            .w_full()
            .child(self.agent_fact_heading(label, value, p, cx))
            .children(under.map(|under| inset(div()).pt_1().pb_1().child(under)))
            .child(crate::motion::reveal(
                SharedString::from(format!("agent-fact-details-{label}")),
                open,
                Some(
                    inset(v_flex())
                        .pt_1()
                        .pb(px(10.))
                        .gap_2()
                        .children(lines)
                        .into_any_element(),
                ),
            ))
    }

    fn agent_fact_heading(
        &self,
        label: &'static str,
        value: AnyElement,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self
            .side
            .agents
            .as_ref()
            .is_some_and(|state| state.facts_open.contains(label));
        // One chevron that turns a quarter as the fact opens, on the fold's own curve (as a server's details do). The
        // "›" and "⌄" glyphs sat at different heights and widths, so the open one dropped below the label's line.
        let chevron = crate::pages::ui::icon(gpui_kit::assets::IconName::ChevronRight, p.icon)
            .size(px(14.))
            .with_tween(
                SharedString::from(format!("agent-fact-chevron-{label}")),
                if open { 0.25 } else { 0. },
                crate::motion::Tween::new(crate::motion::COLLAPSE, crate::motion::ease_out),
                |icon, quarter| icon.transform(Transformation::rotate(percentage(quarter))),
            );
        // A 28 px row: the chevron, the label, and its summary on the right.
        h_flex()
            .id(label)
            .debug_selector(move || format!("agent-fact-{label}"))
            .flex_none()
            .h(px(28.))
            .px_2()
            .gap_2()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(p.hover))
            .child(chevron)
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .child(label),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .justify_end()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .text_color(p.faint)
                    .child(value),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(state) = &mut this.side.agents
                    && !state.facts_open.remove(label)
                {
                    state.facts_open.insert(label);
                }
                cx.notify();
            }))
    }
}
