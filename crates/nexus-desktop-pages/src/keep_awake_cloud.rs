//! Settings › Keep awake › Cloud machines: when the person's cloud machines sleep, and which work keeps them awake.
//! Gateway keeps these per person and organization (`nexus_client::cloud_keep_awake`) and hands them to each machine
//! in its heartbeat's answer, so they apply from any device. A Gateway without the route shows none of them.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Disableable, Side, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::cloud_keep_awake::{self as api, Change, Keep, Settings};

<<<<<<< HEAD
use super::keep_awake_cloud_now::Now;
=======
>>>>>>> origin/main
use super::{Ctx, Verb, fetch, palette, ui};
use crate::palette::Palette;

#[cfg(test)]
#[path = "keep_awake_cloud_tests.rs"]
<<<<<<< HEAD
pub(crate) mod tests;
=======
mod tests;
>>>>>>> origin/main

/// The switches, in the page's order, with their name and what they cover.
const KEEPS: [(Keep, &str, &str); 6] = [
    (
        Keep::Commands,
        "Background commands",
        "Commands an agent left running, and watched terminal commands.",
    ),
    (
        Keep::Previews,
        "Dev servers with an open preview",
        "A server started to keep running, while you have its preview open.",
    ),
    (
        Keep::Browser,
        "Browser work",
        "An agent driving a browser tab on the machine, or a tab you follow.",
    ),
    (
        Keep::Mcp,
        "MCP tool calls",
        "A tool call that still runs on an MCP server.",
    ),
    (
        Keep::Subagents,
        "Sub-agents and subsessions",
        "Work an agent started that still runs after its turn.",
    ),
    (
        Keep::AgentRequests,
        "Agent requests",
        "An agent asks to stay awake, with a reason and an end time.",
    ),
];

const SLEEP_AFTER: [u32; 6] = [5, 15, 30, 60, 120, 240];
const ANSWER_WAIT: [u32; 6] = [0, 15, 30, 60, 120, 240];
const HOLDS: [u32; 6] = [60, 120, 240, 480, 720, 1440];

/// A duration as the picks say it: "30 min", "1 hour", "4 hours".
pub(crate) fn minutes_label(minutes: u32) -> String {
    match minutes {
        60 => "1 hour".into(),
        m if m >= 60 && m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{m} min"),
    }
}

/// One choice of a pick: its label, whether it is the current one, and the change it saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub label: String,
    pub current: bool,
    pub change: Change,
}

/// `values` up to `max`, and `current` too when it is not one of them (a value set elsewhere), in order.
fn bounded(values: &[u32], max: u32, current: u32) -> Vec<u32> {
    let mut list: Vec<u32> = values.iter().copied().filter(|m| *m <= max).collect();
    if !list.contains(&current) {
        list.push(current);
        list.sort_unstable();
    }
    list
}

/// "Sleep after": the organization's default, then the durations up to the limit.
pub(crate) fn sleep_after_choices(settings: &Settings) -> Vec<Choice> {
    let current = settings.values.sleep_after_minutes;
    let org = settings.defaults.sleep_after_minutes.unwrap_or(5);
    let mut choices = vec![Choice {
        label: format!("Organization default ({})", minutes_label(org)),
        current: current.is_none(),
        change: Change::SleepAfter(None),
    }];
    let max = settings.limits.sleep_after_max_minutes;
    let listed = match current {
        Some(minutes) => bounded(&SLEEP_AFTER, max, minutes),
        None => SLEEP_AFTER.iter().copied().filter(|m| *m <= max).collect(),
    };
    choices.extend(listed.into_iter().map(|minutes| Choice {
        label: minutes_label(minutes),
        current: current == Some(minutes),
        change: Change::SleepAfter(Some(minutes)),
    }));
    choices
}

pub(crate) fn answer_wait_choices(settings: &Settings) -> Vec<Choice> {
    let current = settings.values.answer_wait_minutes;
    bounded(&ANSWER_WAIT, u32::MAX, current)
        .into_iter()
        .map(|minutes| Choice {
            label: if minutes == 0 {
                "Off".into()
            } else {
                minutes_label(minutes)
            },
            current: minutes == current,
            change: Change::AnswerWait(minutes),
        })
        .collect()
}

pub(crate) fn task_hold_choices(settings: &Settings) -> Vec<Choice> {
    let current = settings.values.task_hold_minutes;
    bounded(&HOLDS, u32::MAX, current)
        .into_iter()
        .map(|minutes| Choice {
            label: minutes_label(minutes),
            current: minutes == current,
            change: Change::TaskHold(minutes),
        })
        .collect()
}

/// "Each machine": up to the longest run Gateway allows.
pub(crate) fn machine_hold_choices(settings: &Settings) -> Vec<Choice> {
    let current = settings.values.machine_hold_minutes;
    bounded(&HOLDS, settings.limits.machine_hold_max_minutes, current)
        .into_iter()
        .map(|minutes| Choice {
            label: minutes_label(minutes),
            current: minutes == current,
            change: Change::MachineHold(minutes),
        })
        .collect()
}

/// A refused save in the person's words.
pub(crate) fn problem(error: &nexus_client::Error) -> String {
    match error {
        nexus_client::Error::Core(core) if core.code.as_deref() == Some(api::INVALID) => {
            "Gateway does not take that value now. Pick another.".into()
        }
        nexus_client::Error::Core(core) => core.message.clone(),
        other => other.to_string(),
    }
}

/// What the tab knows of the settings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum State {
    Loading,
    /// This Gateway has no keep-awake route.
    NotOffered,
    Failed(String),
    Ready(Settings),
}

pub(crate) struct CloudKeepAwake {
<<<<<<< HEAD
    pub(crate) ctx: Ctx,
    pub(crate) state: State,
    pub(crate) saving: bool,
    pub(crate) problem: Option<String>,
    /// The machines and what holds them (`keep_awake_cloud_now.rs`).
    pub(crate) now: Now,
=======
    ctx: Ctx,
    pub(crate) state: State,
    pub(crate) saving: bool,
    pub(crate) problem: Option<String>,
>>>>>>> origin/main
}

impl CloudKeepAwake {
    pub(crate) fn new(ctx: Ctx, cx: &mut Context<Self>) -> Self {
        let mut tab = CloudKeepAwake {
            ctx,
            state: State::Loading,
            saving: false,
            problem: None,
<<<<<<< HEAD
            now: Now::default(),
        };
        tab.load(cx);
        tab.follow_machines(cx);
=======
        };
        tab.load(cx);
>>>>>>> origin/main
        tab
    }

    /// The account that opened the page is still the signed-in one.
<<<<<<< HEAD
    pub(crate) fn current(&self) -> bool {
=======
    fn current(&self) -> bool {
>>>>>>> origin/main
        self.ctx.gateway.current()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if !self.current() {
            return;
        }
        self.state = State::Loading;
        let request = self.ctx.gateway.request_typed(Verb::Get, api::SETTINGS.into(), None);
        fetch(cx, request, |this, result, _| {
            this.state = match result {
                Ok(answer) => State::Ready(Settings::of(&answer)),
                Err(error) if error.is_not_offered() => State::NotOffered,
                Err(error) => State::Failed(problem(&error)),
            };
        });
    }

    /// Saves `change`, shown at once; a refusal puts the settings back.
    pub(crate) fn save(&mut self, change: Change, cx: &mut Context<Self>) {
        let State::Ready(before) = self.state else { return };
        if self.saving || !self.current() {
            return;
        }
        self.saving = true;
        self.problem = None;
        self.state = State::Ready(before.with(change));
        let request = self
            .ctx
            .gateway
            .request_typed(Verb::Put, api::SETTINGS.into(), Some(change.body()));
        fetch(cx, request, move |this, result, _| {
            this.saving = false;
            match result {
                Ok(answer) => this.state = State::Ready(Settings::of(&answer)),
                Err(error) => {
                    this.state = State::Ready(before);
                    this.problem = Some(problem(&error));
                }
            }
        });
        cx.notify();
    }

    fn pick(
        &self,
        id: &'static str,
        title: &'static str,
        choices: Vec<Choice>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = choices
            .iter()
            .find(|choice| choice.current)
            .map(|choice| choice.label.clone())
            .unwrap_or_default();
        let page = cx.entity().downgrade();
        Button::new(id)
            .ghost()
            .compact()
            .dropdown_caret(true)
            .disabled(self.saving)
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .bg(palette.hover)
            .text_size(px(13.))
            .label(label)
            .accessibility_label(title)
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.check_side(Side::Right).min_w(px(200.));
                for choice in &choices {
                    let (page, change) = (page.clone(), choice.change);
                    menu = menu.item(
                        PopupMenuItem::new(choice.label.clone())
                            .checked(choice.current)
                            .on_click(move |_, _, cx| {
                                if let Some(page) = page.upgrade() {
                                    page.update(cx, |page, cx| page.save(change, cx));
                                }
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    fn synced(title: &'static str, palette: Palette) -> Div {
        ui::group_head(title, palette).child(ui::scope_tag(Lucide::CircleUser, "Synced to your account", palette))
    }

    fn settings(&self, settings: &Settings, palette: Palette, cx: &mut Context<Self>) -> Div {
        let sleep = ui::group(
            [
                Some(
                    ui::setting_row(
                        "Sleep after",
                        "Time with no agent work and nothing from you. A sleeping machine costs nothing.",
                        self.pick(
                            "cloud-awake-sleep-after",
                            "Sleep after",
                            sleep_after_choices(settings),
                            palette,
                            cx,
                        ),
                        palette,
                    )
                    .into_any_element(),
                ),
                Some(
                    ui::setting_row(
                        "Wait for your answer",
                        "An agent that asks for permission keeps the machine awake this long.",
                        self.pick(
                            "cloud-awake-answer-wait",
                            "Wait for your answer",
                            answer_wait_choices(settings),
                            palette,
                            cx,
                        ),
                        palette,
                    )
                    .into_any_element(),
                ),
            ],
            palette,
        );
        let keeps = ui::group(
            KEEPS.map(|(keep, label, detail)| {
                let on = settings.values.keeps.get(keep);
                let toggle = ui::switch(
                    SharedString::from(format!("cloud-awake-keep-{}", keep.key())),
                    on,
                    self.saving,
                    palette,
                )
                .when(!self.saving, |toggle| {
                    toggle.on_click(cx.listener(move |this, _, _, cx| this.save(Change::Keep(keep, !on), cx)))
                });
                Some(ui::setting_row(label, detail, toggle, palette).into_any_element())
            }),
            palette,
        );
        let limits = ui::group(
            [
                Some(
                    ui::setting_row(
                        "Each command or background task",
                        "Past this, the task stops holding the machine. It keeps running.",
                        self.pick(
                            "cloud-awake-task-hold",
                            "Each command or background task",
                            task_hold_choices(settings),
                            palette,
                            cx,
                        ),
                        palette,
                    )
                    .into_any_element(),
                ),
                Some(
                    ui::setting_row(
                        "Each machine",
                        "A machine held this long without a break may sleep.",
                        self.pick(
                            "cloud-awake-machine-hold",
                            "Each machine",
                            machine_hold_choices(settings),
                            palette,
                            cx,
                        ),
                        palette,
                    )
                    .into_any_element(),
                ),
            ],
            palette,
        );
        v_flex()
            .child(Self::synced("Sleep", palette).mt(px(0.)))
            .child(sleep)
            .child(ui::footnote(
                "Gateway applies these to each of your cloud machines, from any device.",
                palette,
            ))
            .child(ui::group_head("What keeps a machine awake", palette))
            .child(keeps)
            .child(ui::footnote(
                "A running turn always counts. A sleeping machine still wakes for its scheduled runs.",
                palette,
            ))
            .child(Self::synced("Longest hold", palette))
            .child(limits)
    }
}

impl Render for CloudKeepAwake {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        if !self.current() {
            return v_flex().child(ui::note("Open Keep awake again for your current account.", palette));
        }
        let body = match &self.state {
            State::Loading => v_flex().child(ui::note("Loading your cloud machine settings…", palette)),
<<<<<<< HEAD
            // This Gateway keeps no settings: only the machines show.
            State::NotOffered => v_flex(),
=======
            State::NotOffered => v_flex().child(ui::note(
                "Your Gateway does not keep cloud machine settings yet.",
                palette,
            )),
>>>>>>> origin/main
            State::Failed(error) => v_flex()
                .gap(px(12.))
                .child(ui::error_line(error.clone(), palette))
                .child(
                    h_flex().child(
                        ui::button("cloud-awake-retry", "Try again", palette)
                            .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                    ),
                ),
            State::Ready(settings) => {
                let settings = *settings;
                self.settings(&settings, palette, cx)
            }
        };
<<<<<<< HEAD
        let first = matches!(self.state, State::NotOffered);
        let now = self.now_group(first, palette, cx);
        body.children(now).children(
=======
        body.children(
>>>>>>> origin/main
            self.problem
                .clone()
                .map(|problem| ui::error_line(problem, palette).mt(px(12.))),
        )
    }
}
