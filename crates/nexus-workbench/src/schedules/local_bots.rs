//! A local bot's runs, in the desktop app while it is open ([`crate::Config::local_bot_runs`]), behind `NEXUS_BOTS`. A personal bot that runs `local` is one
//! whose runs Gateway leaves for its owner's app: on each schedules tick the app renews the runs it holds, finishes the
//! ones whose session ended, and claims new ones.
//!
//! A claimed run starts the way a Workbench schedule's run does: a new session of the bot's agent and model, in the
//! project, worktree, permission mode, effort and payment its trigger's `filter.workbench` names (a moved schedule's,
//! [`super::to_bots`]), with the prompt Gateway built. The app tells Gateway the turn began just before the session
//! starts, so a run is never started twice. When the session's first turn ends, the run is finished: done when the
//! turn completed, with the agent's `OUTCOME:` line (else its last message) as the outcome.
//!
//! While the app is closed nothing claims or renews: queued runs wait, and a run whose lease lapses is Gateway's to
//! retry (its turn never began) or to expire.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};

use super::to_bots::agent_id;
use crate::event::{Effort, PermissionMode, SessionAgent, TurnStatus, Via, WbEvent};
use crate::{NewThread, NewWorktree, Workbench};

/// The most runs one tick claims.
const CLAIMS_PER_TICK: usize = 4;
/// The longest outcome line Gateway keeps.
const MAX_OUTCOME: usize = 1000;
/// The longest reply Gateway keeps.
const MAX_REPLY: usize = 8000;
/// The marker the run's prompt asks the agent to end with.
const OUTCOME: &str = "OUTCOME:";

/// `POST`: claim the oldest queued run of the caller's local bots. 204 when none waits.
pub const CLAIM: &str = "/v1/bots/local/claim";

fn run_path(run_id: &str, action: &str) -> String {
    format!("/v1/bots/local/runs/{run_id}/{action}")
}

/// A run this app holds.
#[derive(Debug, Clone)]
struct Held {
    token: String,
    thread_id: String,
}

/// The runs this app holds, by run id. One app per computer holds them; a restart forgets them and lets them lapse.
fn held() -> &'static Mutex<HashMap<String, Held>> {
    static HELD: OnceLock<Mutex<HashMap<String, Held>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// The agent Gateway names `id` by, the inverse of [`agent_id`].
pub fn agent_of(id: &str) -> Option<SessionAgent> {
    let agents = [
        SessionAgent::Claude,
        SessionAgent::Codex,
        SessionAgent::Nexus,
        SessionAgent::Antigravity,
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode,
        #[cfg(feature = "grok")]
        SessionAgent::Grok,
    ];
    agents.into_iter().find(|agent| agent_id(*agent) == id)
}

/// The session a claimed run starts, from the claim (`bot`, `trigger`, `prompt`); an error names what is missing.
pub fn new_thread(claim: &Value, orchestration: bool) -> std::result::Result<NewThread, String> {
    let bot = &claim["bot"];
    let workbench = &claim["trigger"]["filter"]["workbench"];
    let project_id = workbench["projectId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("the run's trigger names no Workbench project")?
        .to_string();
    let agent_name = bot["agent"].as_str().unwrap_or_default();
    let agent = agent_of(agent_name).ok_or_else(|| format!("this app does not run the agent {agent_name:?}"))?;
    let permission_mode: PermissionMode =
        serde_json::from_value(workbench["permissionMode"].clone()).unwrap_or(PermissionMode::Default);
    let effort: Option<Effort> = serde_json::from_value(workbench["effort"].clone()).unwrap_or(None);
    let via: Via = serde_json::from_value(workbench["via"].clone()).unwrap_or(match bot["pays"].as_str() {
        Some("plan") => Via::Subscription,
        _ => Via::Nexus,
    });
    Ok(NewThread {
        name: None,
        project_id,
        agent,
        model: bot["model"].as_str().map(str::to_string),
        permission_mode,
        effort,
        via,
        provider: None,
        text: claim["prompt"].as_str().unwrap_or_default().to_string(),
        images: vec![],
        worktree: workbench["worktree"]
            .as_bool()
            .unwrap_or(false)
            .then(NewWorktree::default),
        parent: None,
        orchestration,
    })
}

/// The first turn's end in `events`: whether it completed, and the agent's last message before it.
pub fn first_turn(events: &[WbEvent]) -> Option<(bool, Option<String>)> {
    let mut last_text = None;
    for event in events {
        match event {
            WbEvent::Text { text, .. } if !text.trim().is_empty() => last_text = Some(text.clone()),
            WbEvent::TurnEnd { status, .. } => return Some((*status == TurnStatus::Completed, last_text)),
            _ => {}
        }
    }
    None
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The outcome line in the agent's last message: its last `OUTCOME:` line, else its last non-empty line.
pub fn outcome_of(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let line = lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix(OUTCOME).map(str::trim))
        .or_else(|| lines.last().copied())?;
    (!line.is_empty()).then(|| clip(line, MAX_OUTCOME))
}

impl Workbench {
    /// One tick of the local bots (module docs): finish or renew the held runs, then claim new ones.
    pub(crate) async fn run_local_bots(&self) {
        if !self.config().local_bot_runs || !self.bots_on().await {
            return;
        }
        let Some(gateway) = self.inner.host.bots_gateway() else {
            return;
        };
        self.tend_held_runs(&gateway).await;
        for _ in 0..CLAIMS_PER_TICK {
            match gateway.post(CLAIM, json!({})).await {
                Ok(claim) if claim.is_object() && claim.get("token").is_some() => {
                    self.start_local_run(&gateway, &claim).await
                }
                Ok(_) => break,
                Err(error) => {
                    eprintln!("nexus-workbench: local bots: claim: {error}");
                    break;
                }
            }
        }
    }

    async fn tend_held_runs(&self, gateway: &nexus_client::Client) {
        let runs: Vec<(String, Held)> = held()
            .lock()
            .map(|held| held.iter().map(|(id, run)| (id.clone(), run.clone())).collect())
            .unwrap_or_default();
        for (run_id, run) in runs {
            let events: Vec<WbEvent> = self
                .reader()
                .events_after(&run.thread_id, 0)
                .map(|events| events.into_iter().map(|stored| stored.event).collect())
                .unwrap_or_default();
            let answer = match first_turn(&events) {
                Some((done, last)) => {
                    let mut body = json!({ "token": run.token, "done": done });
                    if let Some(last) = &last {
                        if let Some(outcome) = outcome_of(last) {
                            body["outcome"] = json!(outcome);
                        }
                        body["reply"] = json!(clip(last, MAX_REPLY));
                    }
                    let answer = gateway.post(&run_path(&run_id, "finish"), body).await;
                    forget(&run_id);
                    answer
                }
                None => {
                    gateway
                        .post(&run_path(&run_id, "renew"), json!({ "token": run.token }))
                        .await
                }
            };
            if let Err(error) = answer {
                // A lost lease (the run ended or lapsed) is final: stop holding it.
                eprintln!("nexus-workbench: local bot run {run_id}: {error}");
                forget(&run_id);
            }
        }
    }

    async fn start_local_run(&self, gateway: &nexus_client::Client, claim: &Value) {
        let run_id = claim["run"]["id"].as_str().unwrap_or_default().to_string();
        let token = claim["token"].as_str().unwrap_or_default().to_string();
        let attempt = claim["run"]["attempt"].as_u64().unwrap_or(1);
        let fail = |why: String| {
            let path = run_path(&run_id, "finish");
            let body = json!({ "token": token, "done": false, "outcome": clip(&why, MAX_OUTCOME) });
            async move {
                eprintln!("nexus-workbench: local bot run: {why}");
                let _ = gateway.post(&path, body).await;
            }
        };
        let new = match new_thread(claim, self.config().subsessions) {
            Ok(new) => new,
            Err(why) => return fail(why).await,
        };
        if let Err(why) = self.project(&new.project_id) {
            return fail(format!("its project is not on this computer: {why}")).await;
        }
        if let Err(error) = gateway
            .post(&run_path(&run_id, "begin"), json!({ "token": token }))
            .await
        {
            eprintln!("nexus-workbench: local bot run {run_id}: begin: {error}");
            return;
        }
        let request_id = format!("botrun:{run_id}:{attempt}");
        let thread = match self.create_thread_once(new, &request_id).await {
            Ok(thread) => thread,
            Err(why) => return fail(format!("its session did not start: {why}")).await,
        };
        let name = claim["bot"]["name"].as_str().unwrap_or("a bot");
        let text = format!("Nexus started this session for the bot “{name}”, from a run on this computer.");
        if let Err(error) = self.append(&thread.id, WbEvent::Notice { text }) {
            eprintln!("nexus-workbench: {}: {error}", thread.id);
        }
        if let Ok(mut held) = held().lock() {
            held.insert(
                run_id,
                Held {
                    token,
                    thread_id: thread.id,
                },
            );
        }
    }
}

fn forget(run_id: &str) {
    if let Ok(mut held) = held().lock() {
        held.remove(run_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(workbench: Value) -> Value {
        json!({
            "run": { "id": "brun_1", "attempt": 1 },
            "token": "tok",
            "bot": { "name": "Morning triage", "agent": "claude-code", "model": "opus", "pays": "plan" },
            "trigger": { "filter": { "workbench": workbench } },
            "prompt": "Triage the new issues",
        })
    }

    #[test]
    fn a_claim_starts_the_session_its_schedule_would() {
        let new = new_thread(
            &claim(json!({
                "projectId": "p_1", "worktree": true, "permissionMode": "acceptEdits", "via": "subscription",
            })),
            false,
        )
        .expect("a session");
        assert_eq!(new.project_id, "p_1");
        assert_eq!(new.agent, SessionAgent::Claude);
        assert_eq!(new.model.as_deref(), Some("opus"));
        assert_eq!(new.permission_mode, PermissionMode::AcceptEdits);
        assert_eq!(new.via, Via::Subscription);
        assert!(new.worktree.is_some());
        assert_eq!(new.text, "Triage the new issues");
    }

    #[test]
    fn a_claim_without_a_project_or_with_an_unknown_agent_starts_nothing() {
        assert!(new_thread(&claim(json!({})), false).is_err());
        let mut odd = claim(json!({ "projectId": "p_1" }));
        odd["bot"]["agent"] = json!("someone-else");
        assert!(new_thread(&odd, false).is_err());
        // No payment named: the bot's own.
        let plain = new_thread(&claim(json!({ "projectId": "p_1" })), false).expect("a session");
        assert_eq!(plain.via, Via::Subscription);
        assert!(plain.worktree.is_none());
    }

    #[test]
    fn agents_round_trip_through_gateway_names() {
        for agent in [
            SessionAgent::Claude,
            SessionAgent::Codex,
            SessionAgent::Nexus,
            SessionAgent::Antigravity,
        ] {
            assert_eq!(agent_of(agent_id(agent)), Some(agent));
        }
        assert_eq!(agent_of("nope"), None);
    }

    #[test]
    fn the_first_turn_end_says_done_and_the_last_message() {
        let text = |text: &str| WbEvent::Text {
            id: "t".into(),
            text: text.into(),
            parent: None,
        };
        let end = |status| WbEvent::TurnEnd {
            turn_id: "1".into(),
            status,
            cost_usd: None,
            duration_ms: 1,
            error: None,
            cursor: None,
        };
        assert_eq!(first_turn(&[text("working")]), None);
        assert_eq!(
            first_turn(&[
                text("a"),
                text("done\nOUTCOME: all green"),
                end(TurnStatus::Completed),
                text("later")
            ]),
            Some((true, Some("done\nOUTCOME: all green".into())))
        );
        assert_eq!(first_turn(&[end(TurnStatus::Error)]), Some((false, None)));
    }

    #[test]
    fn the_outcome_is_the_last_outcome_line_else_the_last_line() {
        assert_eq!(outcome_of("did it\nOUTCOME: e2e green\n").as_deref(), Some("e2e green"));
        assert_eq!(outcome_of("first\nlast line").as_deref(), Some("last line"));
        assert_eq!(outcome_of("  \n "), None);
    }
}
