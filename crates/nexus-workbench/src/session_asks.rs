//! What a session's agent asks the person for beside its prompts, and what it changed in the app that can still be
//! undone, as the core protocol lists them (docs/protocol, "What an agent asks of the app").

use nexus_protocol::requests::{
    AskedAction, AskedOverlap, AskedSchedule, AskedStart, AskedTimes, AskedTimesKind, SessionAction, SessionRequest,
    SessionRequestKind, StartPlace,
};
use nexus_session_types::placement::Location;

use crate::Workbench;
use crate::app_actions::ActionRequest;
use crate::schedules::approval::ScheduleCard;
use crate::schedules::{Overlap, When};
use crate::session_choice::StartChoice;
use crate::start_resolver::route_id;
use crate::turn_results::wire_time;

/// Both lists of one session, as an app knows them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Asks {
    pub(crate) requests: Vec<SessionRequest>,
    pub(crate) actions: Vec<SessionAction>,
}

impl Workbench {
    /// Each change to these moves the session, so a watch reads them again.
    pub(crate) fn session_asks(&self, thread_id: &str) -> Asks {
        let starts = self.pending_session_choices(thread_id).into_iter().map(start);
        let actions = self.app_action_requests(thread_id).into_iter().map(action);
        let agent = self.inner.host.custom_agent_request(thread_id).map(custom_agent);
        Asks {
            requests: starts.chain(actions).chain(agent).collect(),
            actions: self.undoable_actions(thread_id),
        }
    }
}

fn start(choice: StartChoice) -> SessionRequest {
    let provider = choice.via.map(|via| route_id(via, choice.agent).as_str().to_owned());
    SessionRequest {
        id: choice.id,
        kind: SessionRequestKind::StartSession,
        start: Some(AskedStart {
            title: choice.title,
            prompt: choice.prompt,
            agent: choice.agent.as_str().to_owned(),
            model: choice.model,
            mode: choice.permission_mode.as_str().to_owned(),
            provider,
            project: choice.workspace,
            cross_project: choice.cross_project,
            place: choice.location.map(|location| match location {
                Location::Cloud => StartPlace::Cloud,
                Location::Auto | Location::Local => StartPlace::Computer,
            }),
            cloud: choice.cloud,
            can_remember: choice.can_remember,
            review: choice.review,
        }),
        action: None,
    }
}

/// The app reads all of it with `reviewCustomAgent`.
fn custom_agent(id: String) -> SessionRequest {
    SessionRequest {
        id,
        kind: SessionRequestKind::CustomAgent,
        start: None,
        action: None,
    }
}

fn action(request: ActionRequest) -> SessionRequest {
    let schedule = ScheduleCard::of(&request).map(schedule);
    SessionRequest {
        id: request.id,
        kind: SessionRequestKind::RunAction,
        start: None,
        action: Some(AskedAction {
            action: request.action,
            question: request.question,
            detail: request.detail,
            schedule,
        }),
    }
}

fn schedule(card: ScheduleCard) -> AskedSchedule {
    AskedSchedule {
        id: card.schedule_id,
        title: card.title,
        prompt: card.prompt,
        agent: card.agent.as_str().to_owned(),
        model: card.model,
        mode: card.permission_mode.as_str().to_owned(),
        provider: route_id(card.via, card.agent).as_str().to_owned(),
        worktree: card.worktree,
        repo: card.repo,
        when: times(card.when),
        next_run_at: card.next_run_at.map(wire_time),
        next_run: card.next_run,
        max_runs_per_day: card.max_runs_per_day,
        catch_up: card.catch_up,
        webhook: card.webhook,
        overlap: match card.overlap {
            Overlap::Skip => AskedOverlap::Skip,
            Overlap::Queue => AskedOverlap::Queue,
            Overlap::Allow => AskedOverlap::Allow,
        },
        timeout_minutes: card.timeout_minutes,
    }
}

fn times(when: When) -> AskedTimes {
    let none = AskedTimes {
        kind: AskedTimesKind::Manual,
        minutes: None,
        days: Vec::new(),
        minute: None,
    };
    match when {
        When::Manual => none,
        When::Interval { minutes } => AskedTimes {
            kind: AskedTimesKind::Interval,
            minutes: Some(minutes),
            ..none
        },
        When::Weekly { days, minute } => AskedTimes {
            kind: AskedTimesKind::Weekly,
            days: days.into_iter().map(u32::from).collect(),
            minute: Some(minute.into()),
            ..none
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The person agrees to the whole schedule, so none of it is lost on the way to the app.
    #[test]
    fn a_schedule_is_asked_whole() {
        let card = json!({
            "scheduleId": "sc_1", "title": "Tests", "prompt": "Run the tests", "agent": "claude", "via": "subscription",
            "model": null, "permissionMode": "plan", "worktree": true, "repo": "web",
            "when": {"kind": "weekly", "days": [1, 5], "minute": 540}, "nextRunAt": 1_797_836_400_000_i64,
            "nextRun": "Mon 21 Dec 2026, 09:00", "maxRunsPerDay": 2, "catchUp": true, "webhook": true,
            "overlap": "queue", "timeoutMinutes": 30,
        });
        let request = ActionRequest {
            id: "r_1".into(),
            action: crate::schedules::approval::ACTION.into(),
            question: "Turn on the schedule “Tests”?".into(),
            detail: "It starts on its own.".into(),
            schedule: Some(Box::new(card)),
        };
        let asked = action(request).action.expect("an action").schedule;
        assert_eq!(
            serde_json::to_value(asked).expect("JSON"),
            json!({
                "id": "sc_1", "title": "Tests", "prompt": "Run the tests", "agent": "claude", "model": null,
                "mode": "plan", "provider": "subscription:claude:own", "worktree": true, "repo": "web",
                "when": {"kind": "weekly", "days": [1, 5], "minute": 540}, "nextRunAt": "2026-12-21T07:00:00Z",
                "nextRun": "Mon 21 Dec 2026, 09:00", "maxRunsPerDay": 2, "catchUp": true, "webhook": true,
                "overlap": "queue", "timeoutMinutes": 30,
            })
        );
    }
}
