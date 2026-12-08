//! Session facts read from the same summary as the crew.
use super::*;
use crate::motion::TweenExt as _;
use crate::palette::Palette;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;

impl Workspace {
    pub(super) fn render_agent_facts(
        &self,
        mut body: Stateful<Div>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        use crate::ui::format::{compact_caps, usd_rounded_cents};
        use crate::workspace::code_title::code_meter::permissions;
        let state = self.side.agents.as_ref().unwrap();
        let Some(summary) = &state.summary else {
            return body;
        };
        if let Some((used, capacity)) = summary
            .context_tokens
            .zip(summary.context_window)
            .filter(|(_, size)| *size > 0)
        {
            let share = (used as f64 / capacity as f64).clamp(0., 1.) as f32;
            let mut lines: Vec<AnyElement> = vec![
                format!("{} / {} tokens", compact_caps(used), compact_caps(capacity)).into_any_element(),
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(p.border)
                    .child(div().w(relative(share)).h_full().rounded_full().bg(p.strong))
                    .into_any_element(),
            ];
            if let View::Code(view) = &self.view
                && view.id == state.id
                && view.loaded
            {
                lines.push(
                    div()
                        .text_color(p.faint)
                        .child(if view.more {
                            "Estimated from loaded history. Load older messages for more detail."
                        } else if view.context_estimate.since_compaction {
                            "Estimated since the last compaction or clear."
                        } else {
                            "Estimated from this session's messages and tool calls."
                        })
                        .into_any_element(),
                );
                for part in view.context_estimate.parts(used) {
                    lines.push(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .child(div().flex_1().child(part.label))
                            .child(compact_caps(part.tokens))
                            .into_any_element(),
                    );
                }
            }
            body = body.child(self.agent_fact(
                "Context usage",
                format!("{}% full", (share * 100.).round() as u32),
                None,
                lines,
                p,
                cx,
            ));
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
            .unwrap_or_else(|| self.agents_folder_label());
        let mut lines: Vec<AnyElement> = vec![
            format!("Computer · {computer}").into_any_element(),
            format!("Folder · {folder}").into_any_element(),
        ];
        if let Some(branch) = summary
            .worktree
            .as_ref()
            .map(|worktree| worktree.branch.clone())
            .or_else(|| remote_project.as_ref().and_then(|project| project.branch.clone()))
            .or_else(|| project.and_then(|project| project.branch.clone()))
        {
            lines.push(format!("Branch · {branch}").into_any_element());
        }
        if summary.worktree.as_ref().is_some_and(|worktree| worktree.removed) {
            lines.push("Worktree removed".into_any_element());
        }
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
        body = body.child(self.agent_fact("Environment", name, None, lines, p, cx));
        let via = match summary.via {
            nexus_workbench::event::Via::Subscription => crate::pages::subscriptions::plan_payer(summary.agent),
            _ => "Nexus Gateway · API".to_string(),
        };
        let lines: Vec<AnyElement> = vec![
            format!("Model · {}", summary.model.as_deref().unwrap_or("Organization default")).into_any_element(),
            format!("Who pays · {via}").into_any_element(),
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
        body = body.child(self.agent_fact(
            "Session",
            format!(
                "{} · {}",
                crew_fold::agent_name(summary.agent),
                usd_rounded_cents(summary.cost_usd)
            ),
            // The cost's split by who spent it, under the one place the total shows.
            self.cost_bar(summary.cost_usd, p),
            lines,
            p,
            cx,
        ));
        body
    }

    /// One fact: its heading, what always shows under it (the session's cost split), and its details, which unfold
    /// and fold on the fold's curve (`motion::reveal`) rather than appearing in one frame. The details are built while
    /// folded too, so folding fades them out instead of dropping them. The overview's 12 px gap sits above each part
    /// that shows, so a folded fact takes the same room as before.
    fn agent_fact(
        &self,
        label: &'static str,
        value: String,
        under: Option<AnyElement>,
        lines: Vec<AnyElement>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        use gpui_kit::component::v_flex;
        let open = self
            .side
            .agents
            .as_ref()
            .is_some_and(|state| state.facts_open.contains(label));
        v_flex()
            .w_full()
            .child(self.agent_fact_heading(label, value, p, cx))
            .children(under.map(|under| div().w_full().pt_3().child(under)))
            .child(crate::motion::reveal(
                SharedString::from(format!("agent-fact-details-{label}")),
                open,
                Some(v_flex().w_full().pt_3().gap_3().children(lines).into_any_element()),
            ))
    }

    fn agent_fact_heading(
        &self,
        label: &'static str,
        value: String,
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
        let chevron = crate::pages::ui::icon(gpui_kit::assets::IconName::ChevronRight, p.faint)
            .size(px(12.))
            .with_tween(
                SharedString::from(format!("agent-fact-chevron-{label}")),
                if open { 0.25 } else { 0. },
                crate::motion::Tween::new(crate::motion::COLLAPSE, crate::motion::ease_out),
                |icon, quarter| icon.transform(Transformation::rotate(percentage(quarter))),
            );
        div()
            .id(label)
            .mt_2()
            .py_1()
            .text_size(px(12.))
            .text_color(p.muted)
            .cursor_pointer()
            .child(
                h_flex()
                    .gap_2()
                    .child(chevron)
                    .child(label)
                    .child(div().flex_1().min_w(px(0.)).truncate().text_color(p.faint).child(value)),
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
