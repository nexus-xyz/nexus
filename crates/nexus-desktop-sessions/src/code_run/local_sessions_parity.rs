use std::{sync::Arc, time::Duration};

use nexus_desktop_mcp::outside::{
    Host as _,
    tools::{LIST, SHOW},
};
use nexus_workbench::{
    api::{CreateArgs, UpdateArgs, WorktreeArgs},
    event::{Decision, SessionAgent, StoredEvent, TurnStatus, WbEvent},
    harness::harness,
    local_acp::SessionIdentity,
    run_mark::RUN_VAR,
};
use serde_json::json;

use super::{PeerHost, SessionFixture, start_args};
use crate::{
    code::{CodeReader, CodeStore},
    code_run::LocalSessions,
    outside::GpuiOutside,
};

const LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug)]
enum Step {
    Capabilities,
    Start,
    List,
    Transcript,
    Answer(Decision),
    SendWhileIdle,
    QueueWhileBusy,
    Interrupt,
    Rename,
    Pin,
    Archive(bool),
    Stop,
    SwitchAccount,
}

#[tokio::test]
async fn local_session_parity() {
    let fixture = SessionFixture::with_host(|host| Arc::new(PeerHost(host))).await;
    let outside = Arc::new(fixture.outside(true, false));
    let local = &outside.sessions;
    let scope = fixture.bound.host.scope();
    fixture.runner.check_sidebar_admission(local.keep_running.as_ref());
    let sidebar = CodeStore::open_in(fixture.bound.dir.path(), scope)
        .expect("open sidebar store")
        .expect("sidebar store exists")
        .reader();
    let profile = fixture.approve("load", false).await;
    let context = Context {
        local,
        outside: &outside,
        sidebar,
        project: &fixture.project,
    };
    let mut sessions = [
        Session::new(SessionIdentity::new(SessionAgent::Antigravity, None).unwrap()),
        Session::new(SessionIdentity::Acp(profile)),
    ];

    for step in [
        Step::Capabilities,
        Step::Start,
        Step::List,
        Step::Transcript,
        Step::Answer(Decision::Allow),
        Step::SendWhileIdle,
        Step::QueueWhileBusy,
        Step::Answer(Decision::Deny),
        Step::Interrupt,
        Step::Rename,
        Step::Pin,
        Step::Archive(true),
        Step::Archive(false),
        Step::Stop,
        Step::SwitchAccount,
    ] {
        if matches!(step, Step::SwitchAccount) {
            fixture.switch("account B").await;
            fixture.runner.check_sidebar_admission(local.keep_running.as_ref());
        }
        let mut failures = Vec::new();
        for session in &mut sessions {
            if let Err(error) = session.run(step, &context).await {
                failures.push(format!("{step:?} for {:?}: {error}", session.identity));
            }
        }
        if !failures.is_empty() {
            fixture.bound.wb.shutdown().await;
            fixture.bound.wb.drain_local_acp().await;
            panic!("{}", failures.join("\n"));
        }
    }
    fixture.bound.wb.shutdown().await;
    fixture.bound.wb.drain_local_acp().await;
}

struct Context<'a> {
    local: &'a LocalSessions,
    outside: &'a Arc<GpuiOutside>,
    sidebar: CodeReader,
    project: &'a str,
}

impl Context<'_> {
    async fn tool(&self, name: &'static str, args: serde_json::Value) -> Result<serde_json::Value, String> {
        let outside = self.outside.clone();
        nexus_task::spawn_blocking(move || outside.call(name, args.as_object().unwrap()))
            .await
            .map_err(|error| error.to_string())?
    }
}

struct Session {
    identity: SessionIdentity,
    id: String,
    after: i64,
}

impl Session {
    fn new(identity: SessionIdentity) -> Self {
        Self {
            identity,
            id: String::new(),
            after: 0,
        }
    }

    async fn run(&mut self, step: Step, cx: &Context<'_>) -> Result<(), String> {
        let local = cx.local;
        let custom = matches!(self.identity, SessionIdentity::Acp(_));
        let features = harness(self.identity.agent()).session_features();
        match step {
            Step::Capabilities => self.capabilities(cx).await?,
            Step::Start => {
                let args = start_args(self.identity.agent(), cx.project);
                let started = local.start(self.identity, args, None, None, None).await?;
                self.id = started.summary.id;
                check(
                    started.identity == Some(self.identity),
                    "start returned the wrong identity",
                )?;
            }
            Step::List | Step::SwitchAccount => {
                // Both accounts use this organization scope. The built-in history follows that scope.
                let visible = !matches!(step, Step::SwitchAccount) || !custom;
                let (projects, _) = cx.sidebar.sidebar_overview(Some(local)).await;
                let projects = projects?;
                let sidebar_row = projects
                    .iter()
                    .find(|project| project.id == cx.project)
                    .and_then(|project| project.sessions.iter().find(|row| row.id == self.id));
                check(
                    sidebar_row.is_some() == visible,
                    format!("sidebar row: {sidebar_row:?}"),
                )?;
                let listed = cx.tool(LIST, json!({"project": cx.project})).await?;
                let rows = listed["sessions"]
                    .as_array()
                    .ok_or("list_sessions did not return a session array")?;
                let outside_row = rows.iter().find(|row| row["id"] == self.id);
                check(
                    outside_row.is_some() == visible,
                    format!("list_sessions returned {listed}"),
                )?;
                if let Some(row) = outside_row {
                    check(
                        row["agent"] == self.identity.agent().as_str(),
                        format!("wrong agent in {row}"),
                    )?;
                }
            }
            Step::Transcript => {
                let (_, events) = self.pending(local).await?;
                check(
                    events
                        .iter()
                        .any(|row| matches!(&row.event, WbEvent::User { text, .. } if text == "ask")),
                    "first prompt missing from transcript",
                )?;
                let reply: String = events
                    .iter()
                    .filter_map(|row| match &row.event {
                        WbEvent::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect();
                check(reply == "First second", format!("reply text was {reply:?}"))?;
                let tools: Vec<_> = events
                    .iter()
                    .filter_map(|row| match &row.event {
                        WbEvent::Tool { id, .. } => Some(id.as_str()),
                        _ => None,
                    })
                    .collect();
                check(tools == ["read-1"], format!("transcript tool calls: {tools:?}"))?;
            }
            Step::Answer(decision) => {
                let (request, _) = self.pending(local).await?;
                if features.uses_simple_approvals {
                    let shown = cx.tool(SHOW, json!({"session_id": self.id})).await?;
                    check(
                        shown["pendingApprovals"]
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|row| row["requestId"] == request)),
                        "show_session omitted the pending approval",
                    )?;
                    let answer = local
                        .approve(
                            self.id.clone(),
                            request.clone(),
                            Decision::AllowSession,
                            None,
                            None,
                            None,
                        )
                        .await;
                    check(
                        answer.as_ref().is_err_and(|error| error == super::LOCAL_SETTINGS),
                        format!("custom ACP must refuse session-wide approvals: {answer:?}"),
                    )?;
                }
                local
                    .approve(self.id.clone(), request.clone(), decision, None, None, None)
                    .await?;
                let events = self
                    .wait_events(local, "approval and completed turn", |events| {
                        events.iter().any(|row| {
                            matches!(&row.event, WbEvent::ApprovalResolved {
                        request_id, decision: actual, ..
                    } if request_id == &request && *actual == decision)
                        }) && turn_count(events) >= if decision == Decision::Deny { 2 } else { 1 }
                    })
                    .await?;
                let turns: Vec<_> = events
                    .iter()
                    .filter_map(|row| match &row.event {
                        WbEvent::TurnEnd { status, .. } => Some(*status),
                        _ => None,
                    })
                    .collect();
                check(
                    turns.iter().all(|status| *status == TurnStatus::Completed),
                    format!("turns: {turns:?}"),
                )?;
                let tool_errors: Vec<_> = events
                    .iter()
                    .filter_map(|row| match &row.event {
                        WbEvent::ToolResult { is_error, .. } => Some(*is_error),
                        _ => None,
                    })
                    .collect();
                check(
                    tool_errors == [decision == Decision::Deny],
                    format!("peer tool result did not match {decision:?}: {tool_errors:?}"),
                )?;
                if decision == Decision::Deny {
                    let first_end = events
                        .iter()
                        .find(|row| matches!(row.event, WbEvent::TurnEnd { .. }))
                        .unwrap()
                        .seq;
                    check(
                        events.iter().any(|row| {
                            row.seq > first_end
                                && matches!(&row.event, WbEvent::Text { text, .. } if text.parse::<u32>().is_ok())
                        }),
                        "queued prompt did not reach the peer after the denied turn ended",
                    )?;
                }
                self.after = events.last().unwrap().seq;
            }
            Step::SendWhileIdle => {
                local
                    .send(&self.id, "ask again", &Default::default(), false, None)
                    .await?;
                let (_, events) = self.pending(local).await?;
                check(
                    events
                        .iter()
                        .any(|row| matches!(&row.event, WbEvent::User { text, .. } if text == "ask again")),
                    "second prompt missing from transcript",
                )?;
            }
            Step::QueueWhileBusy => {
                // The built-in composer requests queueing for a harness without steering. Custom ACP
                // queues even with the flag off. process-id gives a different reply from the held turn.
                local
                    .send(
                        &self.id,
                        "process-id",
                        &Default::default(),
                        !custom && !features.steers_mid_turn,
                        None,
                    )
                    .await?;
            }
            Step::Interrupt => {
                local.send(&self.id, "ask", &Default::default(), false, None).await?;
                self.pending(local).await?;
                local.interrupt(self.id.clone()).await?;
                let events = self
                    .wait_events(local, "interrupted turn end", |events| turn_count(events) > 0)
                    .await?;
                check(
                    events.iter().any(|row| {
                        matches!(
                            row.event,
                            WbEvent::TurnEnd {
                                status: TurnStatus::Interrupted,
                                ..
                            }
                        )
                    }),
                    format!("expected Interrupted, got {events:?}"),
                )?;
                self.after = events.last().unwrap().seq;
            }
            Step::Rename | Step::Pin | Step::Archive(_) => {
                let mut args = UpdateArgs {
                    thread_id: self.id.clone(),
                    ..Default::default()
                };
                match step {
                    Step::Rename => args.title = Some("Parity session".into()),
                    Step::Pin => args.pinned = Some(true),
                    Step::Archive(archived) => args.archived = Some(archived),
                    _ => unreachable!(),
                }
                local.update(args).await?;
                let (projects, archive) = cx.sidebar.sidebar_overview(Some(local)).await;
                let (projects, archive) = (projects?, archive?);
                let active = projects
                    .iter()
                    .flat_map(|project| &project.sessions)
                    .find(|row| row.id == self.id);
                let archived = archive.iter().find(|row| row.id == self.id);
                let correct = match step {
                    Step::Rename => active.is_some_and(|row| row.title == "Parity session"),
                    Step::Pin => active.is_some_and(|row| row.pinned),
                    Step::Archive(true) => active.is_none() && archived.is_some(),
                    Step::Archive(false) => active.is_some() && archived.is_none(),
                    _ => unreachable!(),
                };
                check(correct, format!("active row: {active:?}, archived row: {archived:?}"))?;
            }
            Step::Stop => self.stop_marked_peer(local).await?,
        }
        Ok(())
    }

    async fn capabilities(&self, cx: &Context<'_>) -> Result<(), String> {
        let behavior = harness(self.identity.agent());
        let features = behavior.session_features();
        let custom = matches!(self.identity, SessionIdentity::Acp(_));
        let capabilities = [
            ("model selection", behavior.reads_model_catalog(), !custom),
            ("permission modes", !behavior.offered_modes().is_empty(), !custom),
            ("worktrees", features.offers_workspace_choice, !custom),
            ("effort", features.effort_selection, !custom),
            ("mid-turn steering", features.steers_mid_turn, false),
            ("allow-once or deny only", features.uses_simple_approvals, custom),
        ];
        for (name, actual, expected) in capabilities {
            check(actual == expected, format!("{name}: expected {expected}, got {actual}"))?;
        }
        if custom {
            let base = start_args(self.identity.agent(), cx.project);
            for (name, args) in [
                (
                    "model",
                    CreateArgs {
                        model: Some("sample".into()),
                        ..base.clone()
                    },
                ),
                (
                    "mode",
                    CreateArgs {
                        permission_mode: "plan".into(),
                        ..base.clone()
                    },
                ),
                (
                    "worktree",
                    CreateArgs {
                        worktree: Some(WorktreeArgs {
                            branch: None,
                            base: None,
                            review: None,
                            branch_prefix: None,
                        }),
                        ..base.clone()
                    },
                ),
                (
                    "effort",
                    CreateArgs {
                        effort: Some("high".into()),
                        ..base
                    },
                ),
            ] {
                check(
                    cx.local.start(self.identity, args, None, None, None).await.is_err(),
                    format!("start accepted unsupported {name}"),
                )?;
            }
        }
        Ok(())
    }

    async fn pending(&self, local: &LocalSessions) -> Result<(String, Vec<StoredEvent>), String> {
        let events = self
            .wait_events(local, "pending approval", |events| {
                events.iter().any(|row| matches!(row.event, WbEvent::Approval { .. }))
            })
            .await?;
        let request = events
            .iter()
            .find_map(|row| match &row.event {
                WbEvent::Approval { request_id, .. } => Some(request_id.clone()),
                _ => None,
            })
            .unwrap();
        Ok((request, events))
    }

    async fn wait_events(
        &self,
        local: &LocalSessions,
        wanted: &str,
        ready: impl Fn(&[StoredEvent]) -> bool,
    ) -> Result<Vec<StoredEvent>, String> {
        if let Ok(result) = tokio::time::timeout(LIMIT, async {
            loop {
                let events = local.events(self.id.clone(), self.after).await?;
                if ready(&events) {
                    return Ok(events);
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        {
            return result;
        }
        let last = local.events(self.id.clone(), self.after).await?;
        Err(format!("timed out waiting for {wanted}. Transcript events: {last:?}"))
    }

    async fn stop_marked_peer(&mut self, local: &LocalSessions) -> Result<(), String> {
        local
            .send(&self.id, "process-id", &Default::default(), false, None)
            .await?;
        let events = self
            .wait_events(local, "process ID reply and turn end", |events| turn_count(events) > 0)
            .await?;
        let pid = events
            .iter()
            .find_map(|row| match &row.event {
                WbEvent::Text { text, .. } => text.parse::<u32>().ok(),
                _ => None,
            })
            .ok_or("peer did not report its process ID")?;
        let environment = std::fs::read(format!("/proc/{pid}/environ")).map_err(|error| error.to_string())?;
        let prefix = format!("{RUN_VAR}=");
        let mark = environment
            .split(|byte| *byte == 0)
            .find(|entry| entry.starts_with(prefix.as_bytes()) && entry.len() > prefix.len())
            .ok_or("live fixture peer did not carry a run mark")?;

        self.after = events.last().unwrap().seq;
        local
            .send(&self.id, "detached-descendant", &Default::default(), false, None)
            .await?;
        self.wait_events(local, "detached child started", |events| turn_count(events) > 0)
            .await?;
        let before_stop = marked_processes(mark).map_err(|error| error.to_string())?;
        check(
            before_stop.contains(&pid) && before_stop.len() > 1,
            format!("expected a marked peer and child before stop, got {before_stop:?}"),
        )?;

        local.stop(self.id.clone()).await?;
        let deadline = tokio::time::Instant::now() + LIMIT;
        loop {
            let remaining = marked_processes(mark).map_err(|error| error.to_string())?;
            if remaining.is_empty() {
                return Ok(());
            }
            check(
                tokio::time::Instant::now() < deadline,
                format!("processes still carrying the run mark: {remaining:?}"),
            )?;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

fn turn_count(events: &[StoredEvent]) -> usize {
    events
        .iter()
        .filter(|row| matches!(row.event, WbEvent::TurnEnd { .. }))
        .count()
}

fn check(condition: bool, error: impl Into<String>) -> Result<(), String> {
    condition.then_some(()).ok_or_else(|| error.into())
}

fn marked_processes(mark: &[u8]) -> std::io::Result<Vec<u32>> {
    let mut marked = Vec::new();
    for entry in std::fs::read_dir("/proc")? {
        let entry = entry?;
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse().ok()) else {
            continue;
        };
        if std::fs::read(entry.path().join("environ"))
            .is_ok_and(|env| env.split(|byte| *byte == 0).any(|entry| entry == mark))
        {
            marked.push(pid);
        }
    }
    Ok(marked)
}
