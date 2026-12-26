//! Usage's Coding agents, Cloud and Artifacts tabs: how the organization uses coding agents, Nexus Cloud and shared
//! artifacts, as Nexus UI's Usage page shows them.
//!
//! Who sees what. Coding agents: everyone; the Gateway gives a member only their own sessions (`scope: member`).
//! Cloud needs `spend.read_all` and Artifacts `artifacts.manage_all`, which only owners and admins hold: a member
//! sees neither tab, and the page never asks for them. A figure the Gateway reports as `null`, or a route it does not
//! serve, leaves the page: no tile says "not measured", and no figure reads 0 in its place.

use super::org_model::{
    AllowanceStatus, ArtifactUsage, CloudUsage, OwnPlanUsage, SessionCounts, SessionStats, Tile, agent_label,
    audience_label, cloud_tiles, count_text, duration_text, estimate_coverage, estimate_text, hours_text, rate_text,
    route_label, served, session_tiles,
};
use super::*;
use nexus_client::spend;

/// Cloud's permission: the organization's spend (owners and admins).
pub(super) const CLOUD_PERMISSION: &str = "spend.read_all";
/// The most people Cloud's table draws; the rest are counted (a list past 50 rows needs `uniform_list`).
const PEOPLE_SHOWN: usize = 50;
/// Artifacts' permission: every artifact of the organization (owners and admins).
pub(super) const ARTIFACTS_PERMISSION: &str = "artifacts.manage_all";

/// The three tabs' reads. `Ready(None)`: this Gateway does not serve the route.
pub(super) struct OrgReads {
    pub(super) sessions: Load<Option<SessionStats>>,
    pub(super) by_agent: Load<Option<SessionStats>>,
    pub(super) by_route: Load<Option<SessionStats>>,
    pub(super) own_plan: Load<Option<OwnPlanUsage>>,
    pub(super) cloud: Load<Option<CloudUsage>>,
    pub(super) cloud_people: Load<Option<CloudUsage>>,
    pub(super) artifacts: Load<Option<ArtifactUsage>>,
}

impl Default for OrgReads {
    fn default() -> Self {
        OrgReads {
            sessions: Load::Loading,
            by_agent: Load::Loading,
            by_route: Load::Loading,
            own_plan: Load::Loading,
            cloud: Load::Loading,
            cloud_people: Load::Loading,
            artifacts: Load::Loading,
        }
    }
}

/// Whether a tab shows for someone with these permissions.
pub(super) fn tab_shown(tab: Tab, can: impl Fn(&str) -> bool) -> bool {
    match tab {
        Tab::Cloud => can(CLOUD_PERMISSION),
        Tab::Artifacts => can(ARTIFACTS_PERMISSION),
        _ => true,
    }
}

impl UsagePage {
    /// One read of the range: its answer lands in `slot` unless the range or account changed first.
    fn read_org<T: 'static>(
        &self,
        path: String,
        parse: fn(&Value) -> Option<T>,
        slot: fn(&mut OrgReads) -> &mut Load<Option<T>>,
        cx: &mut Context<Self>,
    ) {
        let generation = self.generation;
        let request = self.ctx.gateway.request_typed(Verb::Get, path, None);
        fetch(cx, request, move |this: &mut Self, answer, _| {
            if this.current() && this.generation == generation {
                *slot(&mut this.org) = served(answer, parse);
            }
        });
    }

    fn range_path(&self, route: &str, extra: &[(&str, &str)]) -> String {
        let span = self.span();
        let mut pairs = vec![("from", span.from.as_str()), ("to", span.to.as_str())];
        pairs.extend_from_slice(extra);
        format!("{route}{}", query(&pairs))
    }

    /// The sessions by day: Coding agents' tiles and chart, and Overview's "Active people".
    pub(super) fn load_sessions(&mut self, cx: &mut Context<Self>) {
        self.read_org(
            self.range_path(spend::AGENT_SESSIONS, &[("groupBy", "day")]),
            SessionStats::parse,
            |o| &mut o.sessions,
            cx,
        );
    }

    pub(super) fn load_coding_agents(&mut self, cx: &mut Context<Self>) {
        let sessions = spend::AGENT_SESSIONS;
        self.load_sessions(cx);
        self.read_org(
            self.range_path(sessions, &[("groupBy", "agent")]),
            SessionStats::parse,
            |o| &mut o.by_agent,
            cx,
        );
        self.read_org(
            self.range_path(sessions, &[("groupBy", "via")]),
            SessionStats::parse,
            |o| &mut o.by_route,
            cx,
        );
        self.read_org(
            self.range_path(spend::AGENT_SUBSCRIPTION, &[("groupBy", "agent")]),
            OwnPlanUsage::parse,
            |o| &mut o.own_plan,
            cx,
        );
    }

    pub(super) fn load_cloud(&mut self, cx: &mut Context<Self>) {
        if !self.can(CLOUD_PERMISSION) {
            return;
        }
        let cloud = spend::CLOUD_USAGE;
        self.read_org(
            self.range_path(cloud, &[("groupBy", "day")]),
            CloudUsage::parse,
            |o| &mut o.cloud,
            cx,
        );
        self.read_org(
            self.range_path(cloud, &[("groupBy", "person")]),
            CloudUsage::parse,
            |o| &mut o.cloud_people,
            cx,
        );
        self.load_names(cx);
    }

    pub(super) fn load_artifacts(&mut self, cx: &mut Context<Self>) {
        if !self.can(ARTIFACTS_PERMISSION) {
            return;
        }
        self.read_org(
            self.range_path(spend::ARTIFACT_USAGE, &[]),
            ArtifactUsage::parse,
            |o| &mut o.artifacts,
            cx,
        );
        self.load_names(cx);
    }

    /// Members' names, for the people rows: read once.
    fn load_names(&mut self, cx: &mut Context<Self>) {
        if self.names.is_empty() {
            self.get(nexus_client::account::MEMBERS.into(), cx, |this, a, _| {
                if let Ok(value) = a {
                    this.names = members_of(&value);
                }
            });
        }
    }

    fn name_of(&self, user_id: &str) -> String {
        self.names.get(user_id).cloned().unwrap_or_else(|| user_id.to_string())
    }

    /* -------------------------------------------------------------- coding agents */

    pub(super) fn render_coding_agents(&self, palette: Palette) -> Div {
        let mut body = v_flex().gap(px(16.));
        let stats = match &self.org.sessions {
            // Own-plan usage is its own read: it draws whatever the sessions read did.
            Load::Loading => {
                return body
                    .child(ui::skeleton(5, palette))
                    .children(self.render_own_plan(palette));
            }
            Load::Failed(error) => {
                return body
                    .child(ui::failed(error.clone(), palette))
                    .children(self.render_own_plan(palette));
            }
            Load::Ready(None) => {
                return body
                    .child(ui::empty(
                        "This Gateway does not count agent sessions yet",
                        format!("It needs the release that serves GET {}.", spend::AGENT_SESSIONS),
                        palette,
                    ))
                    .children(self.render_own_plan(palette));
            }
            Load::Ready(Some(stats)) => stats,
        };
        if stats.member {
            body = body.child(ui::note(
                "You see your own sessions. Owners and admins see the whole organization's.",
                palette,
            ));
        }
        body = body.child(kpi_row(session_tiles(stats), palette));
        body = if stats.totals.started == 0 {
            body.child(ui::empty(
                "No agent sessions in this range",
                "Sessions of nexus claude, nexus codex and the other coding agents show here when they start.",
                palette,
            ))
        } else {
            body.child(series_card(
                "Sessions by day",
                "UTC days · sessions started",
                &stats.bars,
                palette,
            ))
            .children(outcome_table(
                "By agent",
                "Agent",
                &self.org.by_agent,
                agent_label,
                palette,
            ))
            .children(outcome_table(
                "By access route",
                "Access route",
                &self.org.by_route,
                route_label,
                palette,
            ))
        };
        body.children(self.render_own_plan(palette))
    }

    /// Own-plan usage by agent; None when this Gateway does not report it or no agent reported a call in the range.
    fn render_own_plan(&self, palette: Palette) -> Option<Div> {
        let card = v_flex().child(card_head(
            "On their own plan",
            "Claude or ChatGPT plans · a list-price estimate, never a charge",
            palette,
        ));
        let usage = match &self.org.own_plan {
            Load::Loading => return Some(card.child(ui::skeleton(2, palette))),
            Load::Failed(error) => return Some(card.child(ui::failed(error.clone(), palette))),
            Load::Ready(None) => return None,
            Load::Ready(Some(usage)) if usage.groups.is_empty() => return None,
            Load::Ready(Some(usage)) => usage,
        };
        let mut card = card.child(
            ui::head_row(palette)
                .child(cell(160., "Agent", palette.faint))
                .children(
                    ["Calls", "Input tokens", "Output tokens", "Estimate"].map(|c| right(120., c, palette.faint)),
                ),
        );
        // A figure the agents did not report is a blank cell, never 0.
        let row = |name: String, figures: &super::org_model::OwnPlan, color: Hsla| {
            h_flex()
                .min_h(px(32.))
                .gap(px(12.))
                .px(px(8.))
                .child(cell(160., name, color))
                .child(right(120., count_text(figures.calls).unwrap_or_default(), color))
                .child(right(
                    120.,
                    figures.input_tokens.map(compact_with_billions).unwrap_or_default(),
                    color,
                ))
                .child(right(
                    120.,
                    figures.output_tokens.map(compact_with_billions).unwrap_or_default(),
                    color,
                ))
                .child(right(
                    120.,
                    estimate_text(figures.estimate.as_deref()).unwrap_or_default(),
                    color,
                ))
        };
        for (agent, figures) in &usage.groups {
            card = card.child(row(agent_label(agent), figures, palette.foreground));
        }
        card = card.child(row("Total".into(), &usage.totals, palette.strong));
        Some(card.children(estimate_coverage(&usage.totals).map(|text| ui::note(text, palette))))
    }

    /* -------------------------------------------------------------- cloud */

    pub(super) fn render_cloud(&self, palette: Palette) -> Div {
        let body = v_flex().gap(px(16.));
        if !self.can(CLOUD_PERMISSION) {
            return body.child(ui::note(
                "Only owners and admins see the organization's cloud usage.",
                palette,
            ));
        }
        let usage = match &self.org.cloud {
            Load::Loading => return body.child(ui::skeleton(5, palette)),
            Load::Failed(error) => return body.child(ui::failed(error.clone(), palette)),
            Load::Ready(None) => {
                return body.child(ui::empty(
                    "This Gateway does not report cloud usage yet",
                    format!("It needs the release that serves GET {}.", spend::CLOUD_USAGE),
                    palette,
                ));
            }
            Load::Ready(Some(usage)) => usage,
        };
        let mut body = body.child(kpi_row(cloud_tiles(usage), palette));
        if usage.allowance_status == AllowanceStatus::Unavailable {
            body = body.child(ui::note(
                "Couldn't read the plan's included cloud hours. The usage figures are complete.",
                palette,
            ));
        }
        if usage.totals.sessions == 0 && usage.totals.machine_hours == 0. {
            return body.child(ui::empty(
                "No cloud usage in this range",
                "Cloud sessions that people start show here, with the hours their machines ran.",
                palette,
            ));
        }
        let body = body.child(series_card("Machine hours by day", "UTC days", &usage.bars, palette));
        let mut people = v_flex().child(card_head("By person", "most hours first", palette));
        match &self.org.cloud_people {
            Load::Loading => people = people.child(ui::skeleton(3, palette)),
            Load::Failed(error) => people = people.child(ui::failed(error.clone(), palette)),
            Load::Ready(None) => return body,
            Load::Ready(Some(by_person)) => {
                people = people.child(
                    ui::head_row(palette)
                        .child(cell(220., "Person", palette.faint))
                        .children(["Sessions", "Machine hours", "Plan hours"].map(|c| right(120., c, palette.faint))),
                );
                for (user_id, figures) in by_person.groups.iter().take(PEOPLE_SHOWN) {
                    people = people.child(
                        h_flex()
                            .min_h(px(32.))
                            .gap(px(12.))
                            .px(px(8.))
                            .child(cell(220., self.name_of(user_id), palette.foreground))
                            .child(right(120., ui::count(figures.sessions), palette.foreground))
                            .child(right(120., hours_text(figures.machine_hours), palette.foreground))
                            .child(right(120., hours_text(figures.plan_hours), palette.foreground)),
                    );
                }
                let rest = by_person.groups.len().saturating_sub(PEOPLE_SHOWN);
                if rest > 0 {
                    people = people.child(ui::note(
                        format!("And {} more people, each with fewer hours.", ui::count(rest as u64)),
                        palette,
                    ));
                }
            }
        }
        body.child(people)
    }

    /* -------------------------------------------------------------- artifacts */

    pub(super) fn render_artifacts(&self, palette: Palette) -> Div {
        let body = v_flex().gap(px(16.));
        if !self.can(ARTIFACTS_PERMISSION) {
            return body.child(ui::note(
                "Only owners and admins see what the organization shared.",
                palette,
            ));
        }
        let usage = match &self.org.artifacts {
            Load::Loading => return body.child(ui::skeleton(5, palette)),
            Load::Failed(error) => return body.child(ui::failed(error.clone(), palette)),
            Load::Ready(None) => {
                return body.child(ui::empty(
                    "This Gateway does not report artifacts yet",
                    format!("It needs the release that serves GET {}.", spend::ARTIFACT_USAGE),
                    palette,
                ));
            }
            Load::Ready(Some(usage)) => usage,
        };
        let body = body.child(
            h_flex()
                .gap(px(12.))
                .flex_wrap()
                .items_stretch()
                .child(kpi(
                    "Shared",
                    ui::count(usage.published()),
                    "pages and sessions",
                    palette,
                ))
                .child(kpi("Pages", ui::count(usage.pages), "with an active share", palette))
                .child(kpi(
                    "Opens outside",
                    ui::count(usage.opens),
                    "public links and named readers",
                    palette,
                ))
                .child(kpi(
                    "Access requests",
                    ui::count(usage.requests),
                    "waiting for an answer",
                    palette,
                )),
        );
        if usage.published() == 0 {
            return body.child(ui::empty(
                "Nothing shared in this range",
                "Pages and sessions that people share show here. Opens by members are not recorded.",
                palette,
            ));
        }
        let mut audiences = v_flex().child(card_head("Shares by audience", "active shares", palette));
        for (audience, count) in &usage.by_audience {
            audiences = audiences.child(
                h_flex()
                    .min_h(px(32.))
                    .gap(px(12.))
                    .px(px(8.))
                    .child(cell(220., audience_label(audience), palette.foreground))
                    .child(right(120., ui::count(*count), palette.foreground)),
            );
        }
        let mut authors = v_flex().child(card_head("Top authors", "by shares", palette));
        for (rank, (user_id, count)) in usage.top_authors.iter().enumerate() {
            authors = authors.child(
                h_flex()
                    .min_h(px(32.))
                    .gap(px(12.))
                    .px(px(8.))
                    .child(cell(32., format!("{}", rank + 1), palette.faint))
                    .child(cell(220., self.name_of(user_id), palette.foreground))
                    .child(right(120., ui::count(*count), palette.foreground)),
            );
        }
        body.child(series_card(
            "Shares by day",
            "UTC days",
            &usage.bars,
            palette,
        ))
        .child(audiences)
        .child(authors)
        .child(ui::note(
            format!(
                "Outside the organization: {} named readers, {} reports of public links. Opens by members are not recorded.",
                ui::count(usage.readers),
                ui::count(usage.reports)
            ),
            palette,
        ))
    }
}

/// A day series as thin bars under a head.
fn series_card(title: &'static str, meta: &'static str, values: &[f64], palette: Palette) -> Div {
    v_flex()
        .child(card_head(title, meta, palette))
        .child(sparkline(values, 440., palette))
}

/// A row of KPI tiles.
fn kpi_row(tiles: Vec<Tile>, palette: Palette) -> Div {
    h_flex().gap(px(12.)).flex_wrap().items_stretch().children(
        tiles
            .into_iter()
            .map(|(title, value, note)| kpi(title, value, note, palette)),
    )
}

/// Sessions by one key (an agent, a route) and their outcomes. Running: started, with no outcome yet. None when this
/// Gateway does not serve the grouping. A rate or a median with no ended session is a blank cell, never 0.
fn outcome_table(
    title: &'static str,
    first: &'static str,
    load: &Load<Option<SessionStats>>,
    name: fn(&str) -> String,
    palette: Palette,
) -> Option<Div> {
    let card = v_flex().child(card_head(title, "", palette));
    let rows: &[(String, SessionCounts)] = match load {
        Load::Loading => return Some(card.child(ui::skeleton(2, palette))),
        Load::Failed(error) => return Some(card.child(ui::failed(error.clone(), palette))),
        Load::Ready(None) => return None,
        Load::Ready(Some(stats)) => &stats.groups,
    };
    let columns = [
        "Sessions",
        "Succeeded",
        "Failed",
        "Interrupted",
        "Lost",
        "Running",
        "Success",
        "Median",
    ];
    let mut card = card.child(
        ui::head_row(palette)
            .child(cell(160., first, palette.faint))
            .children(columns.map(|c| right(80., c, palette.faint))),
    );
    for (key, counts) in rows {
        let figures = [
            counts.started,
            counts.succeeded,
            counts.failed,
            counts.interrupted,
            counts.lost,
            counts.running(),
        ];
        card = card.child(
            h_flex()
                .min_h(px(32.))
                .gap(px(12.))
                .px(px(8.))
                .child(cell(160., name(key), palette.foreground))
                .children(figures.map(|n| right(80., ui::count(n), palette.foreground)))
                .child(right(
                    80.,
                    rate_text(counts.success_rate).unwrap_or_default(),
                    palette.foreground,
                ))
                .child(right(
                    80.,
                    duration_text(counts.median_ms).unwrap_or_default(),
                    palette.foreground,
                )),
        );
    }
    Some(card)
}
