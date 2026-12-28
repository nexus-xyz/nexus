//! Schedules in the sidebar: a project with scheduled sessions shows a clock on its head, and one whose schedule an
//! agent added and nobody turned on yet says "Off · waiting for you". A click opens Settings › Schedules at that
//! schedule (`pages::focus_schedule`), where the person turns it on, edits or deletes it.
//!
//! The marks come from the Code sessions store, read off the UI thread every [`REFRESH`], whichever app runs the
//! schedules, and count only the schedules that the signed-in person sees. They are kept for the app as a whole
//! ([`ScheduleMarks`], by who looks), not on `Workspace`. A server's or cloud machine's projects show none: Settings ›
//! Schedules lists those.

use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::schedules::{Schedule, elsewhere};

use super::settings_registry::Dest;
use super::{Workspace, glyph};
use crate::palette::Palette;
use crate::ui::tooltip::Tip as _;

/// How often the marks are read again.
const REFRESH: Duration = Duration::from_secs(60);
/// The words of a project whose agent-added schedule waits for the person.
pub(super) const WAITING: &str = "Off · waiting for you";

/// A project's schedules, as its head shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mark {
    pub count: usize,
    /// The first schedule an agent added that waits off for the person: the click opens the page at it.
    pub waiting: Option<String>,
}

/// Who looks: the organization's store scope, and the fingerprint of the sign-in.
type Who = (String, Option<String>);

/// Each person's marks in each organization, by local project id.
#[derive(Default)]
pub(super) struct ScheduleMarks(HashMap<Who, HashMap<String, Mark>>);

impl Global for ScheduleMarks {}

/// Each project's mark, from its schedules.
pub(super) fn marks(schedules: &[Schedule]) -> HashMap<String, Mark> {
    let mut marks: HashMap<String, Mark> = HashMap::new();
    for schedule in schedules {
        let mark = marks.entry(schedule.project_id.clone()).or_insert(Mark {
            count: 0,
            waiting: None,
        });
        mark.count += 1;
        if mark.waiting.is_none() && schedule.waits_for_person() {
            mark.waiting = Some(schedule.id.clone());
        }
    }
    marks
}

/// The mark of a project with these local ids (a Gateway project's copies here, or one folder): their schedules
/// together. None when none of them has a schedule.
pub(super) fn of(marks: &HashMap<String, Mark>, ids: &[String]) -> Option<Mark> {
    ids.iter().filter_map(|id| marks.get(id)).fold(None, |sum, mark| {
        Some(match sum {
            None => mark.clone(),
            Some(sum) => Mark {
                count: sum.count + mark.count,
                waiting: sum.waiting.or_else(|| mark.waiting.clone()),
            },
        })
    })
}

/// Who looks at the schedules in this window. None before the organization is known.
fn who(workspace: &Workspace) -> Option<Who> {
    Some((workspace.code_scope.clone()?, workspace.gateway.signed_in_as()))
}

/// The schedules in this computer's store that this person sees, as marks. A store that can't be read has none.
fn read((scope, sign_in): &Who) -> HashMap<String, Mark> {
    let Ok(Some(store)) = crate::local_store::open() else {
        return HashMap::new();
    };
    let who = elsewhere::Who {
        scope,
        sign_in: sign_in.as_deref(),
    };
    let mut schedules = elsewhere::list(&store, who).unwrap_or_default();
    schedules.retain(|schedule| !schedule.newer);
    marks(&schedules)
}

/// Reads the window's organization's marks now, then every [`REFRESH`], while the window lives.
pub(super) fn watch(cx: &mut Context<Workspace>) {
    cx.spawn(async move |this, cx| {
        loop {
            let Ok(looks) = this.update(cx, |this, _| who(this)) else {
                break;
            };
            if let Some(looks) = looks {
                let key = looks.clone();
                let found = cx.background_executor().spawn(async move { read(&looks) }).await;
                let kept = this.update(cx, |_, cx| {
                    let all = cx.default_global::<ScheduleMarks>();
                    let changed = all.0.get(&key) != Some(&found);
                    if changed {
                        all.0.insert(key, found);
                        cx.notify();
                    }
                });
                if kept.is_err() {
                    break;
                }
            }
            cx.background_executor().timer(crate::wakeups::pace(REFRESH, cx)).await;
        }
    })
    .detach();
}

/// The project head's schedule mark for local projects `ids`: "Off · waiting for you", else a clock. None without
/// schedules. `key` names the head.
pub(super) fn mark(
    workspace: &Workspace,
    key: &str,
    ids: &[String],
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    let mark = of(cx.try_global::<ScheduleMarks>()?.0.get(&who(workspace)?)?, ids)?;
    let waiting = mark.waiting.clone();
    let base = h_flex()
        .id(SharedString::from(format!("project-schedules-{key}")))
        .flex_none()
        .gap(px(4.))
        .items_center()
        .cursor_pointer()
        // The head folds on a click: this mark opens the schedules instead.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            if let Some(id) = &waiting {
                crate::pages::focus_schedule(id);
            }
            this.open_dest(Dest::Schedules, window, cx);
        }));
    Some(match mark.waiting {
        Some(_) => base
            .child(glyph(Lucide::AlarmClockOff, palette.foreground))
            .child(div().text_size(px(11.)).text_color(palette.foreground).child(WAITING))
            .into_any_element(),
        None => base
            .tip_status(match mark.count {
                1 => "1 schedule".to_string(),
                count => format!("{count} schedules"),
            })
            .child(glyph(Lucide::AlarmClock, palette.faint))
            .into_any_element(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
    use nexus_workbench::schedules::{ScheduleInput, When};

    fn schedule(id: &str, project: &str, enabled: bool, by: Option<&str>) -> Schedule {
        let input = ScheduleInput {
            project_id: project.into(),
            title: None,
            prompt: "Check the build.".into(),
            agent: SessionAgent::Claude,
            model: None,
            permission_mode: PermissionMode::Default,
            effort: None,
            via: Via::Subscription,
            worktree: true,
            repo: None,
            when: When::Manual,
            enabled,
            max_runs_per_day: None,
            catch_up: true,
            overlap: Default::default(),
            timeout_minutes: None,
        };
        Schedule::build(input, id.into(), None, by.map(String::from), 0, &chrono::Utc).expect("valid")
    }

    #[test]
    fn a_project_waits_for_the_person_only_for_an_agents_schedule_that_is_off() {
        let marks = marks(&[
            schedule("s_on", "web", true, Some("t_1")),
            schedule("s_mine", "web", false, None),
            schedule("s_wait", "api", false, Some("t_2")),
        ]);
        assert_eq!(
            marks.get("web").cloned(),
            Some(Mark {
                count: 2,
                waiting: None
            })
        );
        assert_eq!(marks["api"].waiting.as_deref(), Some("s_wait"));
        // A Gateway project's copies here count together, and one waiting schedule makes the head wait.
        let both = of(&marks, &["web".into(), "api".into()]).expect("a mark");
        assert_eq!((both.count, both.waiting.as_deref()), (3, Some("s_wait")));
        assert_eq!(of(&marks, &["docs".into()]), None);
    }
}
