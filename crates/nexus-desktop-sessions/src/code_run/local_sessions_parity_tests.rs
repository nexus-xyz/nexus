use std::{sync::Arc, time::Duration};

use nexus_desktop_mcp::outside::{
    Host as _,
    tools::{LIST, SHOW},
};
use nexus_workbench::{
    Workbench,
    api::{CreateArgs, UpdateArgs, WorktreeArgs},
    event::{Decision, SessionAgent, StoredEvent, TurnStatus, WbEvent},
    harness::harness,
    local_acp::SessionIdentity,
    process,
    run_mark::{LEFTOVER_GRACE, RUN_VAR},
};
use serde_json::json;

use super::{PeerHost, SessionFixture, start_args};
use crate::{
    code::{CodeReader, CodeStore},
    code_run::LocalSessions,
    outside::GpuiOutside,
};

const LIMIT: Duration = Duration::from_secs(10);
// The detached child in the ACP peer fixture exits on its own after this long.
const DETACHED_CHILD_LIFETIME: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug)]
enum Step {
    Capabilities,
    Start,
    List,
    Transcript,
    Answer(Decision),
    SessionApproval,
    SendWhileIdle,
    QueueWhileBusy,
    Interrupt,
    Rename,
    Pin,
    Archive(bool),
    Stop,
    ListAfterSwitch,
    ListAfterReturn,
}

#[test]
fn local_session_parity() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let fixture = runtime.block_on(SessionFixture::with_host(|host| Arc::new(PeerHost(host))));
    let _cleanup = Cleanup {
        runtime: &runtime,
        workbench: &fixture.bound.wb,
    };
    runtime.block_on(check_parity(&fixture));
}

struct Cleanup<'a> {
    runtime: &'a tokio::runtime::Runtime,
    workbench: &'a Workbench,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        self.runtime.block_on(async {
            self.workbench.shutdown().await;
            self.workbench.drain_local_acp().await;
        });
    }
}

async fn check_parity(fixture: &SessionFixture) {
    let project_path = fixture.bound.dir.path();
    fixture
        .bound
        .wb
        .set_worktree_roots(Some(project_path.join("worktrees")), None);
    crate::code_run::tests::git(project_path, &["init", "-b", "main"]);
    crate::code_run::tests::git(
        project_path,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "--allow-empty",
            "-m",
            "Fixture",
        ],
    );
    let outside = Arc::new(fixture.outside(true, false));
    let local = &outside.sessions;
    let scope = fixture.bound.host.scope();
    assert!(
        fixture
            .runner
            .adapter()
            .check_sidebar_admission(local.keep_running.as_ref()),
        "initial sidebar admission"
    );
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

    // Finish each held turn within its group. The other peer may take time to start.
    let groups: &[&[Step]] = &[
        &[Step::Capabilities],
        &[Step::Start, Step::Transcript, Step::Answer(Decision::Allow)],
        &[Step::List],
        &[Step::SendWhileIdle, Step::QueueWhileBusy, Step::Answer(Decision::Deny)],
        &[Step::SessionApproval],
        &[Step::Interrupt],
        &[Step::Rename, Step::Pin],
        // Archiving also stops the peer. Check the explicit stop on the original run first.
        &[Step::Stop],
        &[Step::Archive(true), Step::Archive(false)],
        &[Step::ListAfterSwitch],
        &[Step::ListAfterReturn],
    ];
    let mut expired = None;
    for &group in groups {
        match group {
            [Step::ListAfterSwitch] => {
                let custom = &sessions[1];
                local
                    .send(&custom.id, "ask on account A", &Default::default(), false, None)
                    .await
                    .expect("account switch: send to custom ACP");
                expired = Some(
                    custom
                        .pending(local)
                        .await
                        .expect("account switch: custom approval is pending")
                        .0,
                );
                fixture.switch("account B").await;
                assert!(
                    fixture
                        .runner
                        .adapter()
                        .check_sidebar_admission(local.keep_running.as_ref()),
                    "sidebar admission for account B"
                );
            }
            [Step::ListAfterReturn] => {
                fixture.switch("account A").await;
                assert!(
                    fixture
                        .runner
                        .adapter()
                        .check_sidebar_admission(local.keep_running.as_ref()),
                    "sidebar admission on return to account A"
                );
            }
            _ => {}
        }
        let mut failures = Vec::new();
        for session in &mut sessions {
            for &step in group {
                if let Err(error) = session.run(step, &context).await {
                    failures.push(format!("{step:?} for {:?}: {error}", session.identity));
                    break;
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        if matches!(group, [Step::ListAfterReturn]) {
            let request = expired.as_deref().expect("custom approval before account switch");
            sessions[1]
                .wait_events(local, "approval expired on account switch", |events| {
                    events.iter().any(|row| {
                        matches!(&row.event, WbEvent::ApprovalResolved {
                    request_id, decision: Decision::Expired, ..
                } if request_id == request)
                    })
                })
                .await
                .expect("account switch: custom ACP approval expires");
        }
    }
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
    peer_pid: Option<u32>,
}

impl Session {
    fn new(identity: SessionIdentity) -> Self {
        Self {
            identity,
            id: String::new(),
            after: 0,
            peer_pid: None,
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
            Step::List | Step::ListAfterSwitch | Step::ListAfterReturn => {
                // Both accounts use this organization scope. The built-in history follows that scope.
                let visible = !matches!(step, Step::ListAfterSwitch) || !custom;
                let (projects, _) = cx.sidebar.sidebar_overview(None, Some(local)).await;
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
                let shown = cx.tool(SHOW, json!({"session_id": self.id})).await?;
                // This outside-access field exists only for custom ACP. Both paths showed the
                // request in the shared transcript above.
                let exposes_pending = if custom {
                    shown["pendingApprovals"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row["requestId"] == request))
                } else {
                    shown.get("pendingApprovals").is_some()
                };
                check(
                    exposes_pending == custom,
                    format!("unexpected show_session approval view: {shown}"),
                )?;
                local
                    .approve(self.id.clone(), request.clone(), decision, None, None, None)
                    .await?;
                let separate_follow_up = custom || !features.steers_mid_turn;
                let expected_turns = if decision == Decision::Deny && separate_follow_up {
                    2
                } else {
                    1
                };
                let events = self
                    .wait_events(local, "approval and completed turn", |events| {
                        events.iter().any(|row| {
                            matches!(&row.event, WbEvent::ApprovalResolved {
                        request_id, decision: actual, ..
                    } if request_id == &request && *actual == decision)
                        }) && turn_count(events) >= expected_turns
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
                    let (pid, seq) = peer_pid(&events).ok_or("busy follow-up never reached the peer")?;
                    check(
                        (seq > first_end) == separate_follow_up,
                        "busy follow-up reached the wrong turn",
                    )?;
                    self.peer_pid = Some(pid);
                }
                self.after = events.last().unwrap().seq;
            }
            Step::SessionApproval => {
                let (request, _) = self.send_for_approval(local, "ask for session approval").await?;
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
                let expected = if features.uses_simple_approvals {
                    check(
                        answer.as_ref().is_err_and(|error| error == super::LOCAL_SETTINGS),
                        format!("session-wide approval should be refused: {answer:?}"),
                    )?;
                    local
                        .approve(self.id.clone(), request.clone(), Decision::Allow, None, None, None)
                        .await?;
                    Decision::Allow
                } else {
                    answer?;
                    Decision::AllowSession
                };
                let events = self
                    .wait_events(local, "session approval and turn end", |events| {
                        turn_count(events) > 0
                            && events.iter().any(|row| {
                                matches!(&row.event,
                        WbEvent::ApprovalResolved { request_id, decision, .. }
                        if request_id == &request && *decision == expected)
                            })
                    })
                    .await?;
                self.after = events.last().unwrap().seq;
            }
            Step::SendWhileIdle => {
                let (_, events) = self.send_for_approval(local, "ask again").await?;
                check(
                    events
                        .iter()
                        .any(|row| matches!(&row.event, WbEvent::User { text, .. } if text == "ask again")),
                    "second prompt missing from transcript",
                )?;
            }
            Step::QueueWhileBusy => {
                // Antigravity lacks steering, too. Custom ACP queues by identity, with the flag off.
                local
                    .send(&self.id, "process-id", &Default::default(), false, None)
                    .await?;
                if !custom && features.steers_mid_turn {
                    self.wait_events(local, "follow-up delivered to the held turn", |events| {
                        peer_pid(events).is_some()
                    })
                    .await?;
                }
                let held = local.events(self.id.clone(), self.after).await?;
                check(turn_count(&held) == 0, "held turn ended before it was answered")?;
                check(
                    peer_pid(&held).is_some() == (!custom && features.steers_mid_turn),
                    "follow-up delivery while approval is still open",
                )?;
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
                let (projects, archive) = cx.sidebar.sidebar_overview(None, Some(local)).await;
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
        let base = CreateArgs {
            text: "process-id".into(),
            ..start_args(self.identity.agent(), cx.project)
        };
        for (name, supported, args) in [
            (
                "model",
                behavior.reads_model_catalog(),
                CreateArgs {
                    model: Some("sample".into()),
                    ..base.clone()
                },
            ),
            (
                "permission mode",
                behavior
                    .offered_modes()
                    .contains(&nexus_workbench::event::PermissionMode::Plan),
                CreateArgs {
                    permission_mode: "plan".into(),
                    ..base.clone()
                },
            ),
            (
                "worktree",
                features.offers_workspace_choice,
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
                features.effort_selection,
                CreateArgs {
                    effort: Some("high".into()),
                    ..base
                },
            ),
        ] {
            match cx.local.start(self.identity, args, None, None, None).await {
                Ok(started) => {
                    cx.local.stop(started.summary.id).await?;
                    check(supported, format!("start accepted unsupported {name}"))?;
                }
                Err(error) => check(
                    !supported && (error == super::LOCAL_SETTINGS || error.contains(name)),
                    format!("start with {name} (supported: {supported}): {error}"),
                )?,
            }
        }
        Ok(())
    }

    async fn send_for_approval(
        &self,
        local: &LocalSessions,
        prompt: &str,
    ) -> Result<(String, Vec<StoredEvent>), String> {
        local.send(&self.id, prompt, &Default::default(), false, None).await?;
        self.pending(local).await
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
        let (pid, _) = peer_pid(&events).ok_or("peer did not report its process ID")?;
        check(
            Some(pid) == self.peer_pid,
            format!("peer PID changed before stop: {:?} to {pid}", self.peer_pid),
        )?;
        let environment = std::fs::read(format!("/proc/{pid}/environ")).map_err(|error| error.to_string())?;
        let prefix = format!("{RUN_VAR}=");
        let mark = environment
            .split(|byte| *byte == 0)
            .find(|entry| entry.starts_with(prefix.as_bytes()) && entry.len() > prefix.len())
            .ok_or("live fixture peer did not carry a run mark")?;

        let stop_limit = process::GRACE + process::TERM_GRACE + LEFTOVER_GRACE + Duration::from_secs(2);
        assert!(
            stop_limit < DETACHED_CHILD_LIFETIME,
            "stop limit {stop_limit:?} must be shorter than the fixture child's lifetime {DETACHED_CHILD_LIFETIME:?}"
        );
        // Start the clock before creating the child so it cannot exit on its own before this deadline.
        let started = tokio::time::Instant::now();
        let deadline = started + stop_limit;
        self.after = events.last().unwrap().seq;
        tokio::time::timeout_at(deadline, async {
            local
                .send(&self.id, "detached-descendant", &Default::default(), false, None)
                .await?;
            self.wait_events(local, "detached child started", |events| turn_count(events) > 0)
                .await
        })
        .await
        .map_err(|_| format!("timed out starting the detached child of {pid}"))??;
        let before_stop = marked_processes(mark).map_err(|error| error.to_string())?;
        let detached: Vec<_> = before_stop.iter().copied().filter(|marked| *marked != pid).collect();
        check(
            before_stop.contains(&pid) && !detached.is_empty(),
            format!("expected a marked peer and child before stop, got {before_stop:?}"),
        )?;

        tokio::time::timeout_at(deadline, local.stop(self.id.clone()))
            .await
            .map_err(|_| {
                format!(
                    "stop timed out after {:?} for peer {pid} and detached PIDs {detached:?}",
                    started.elapsed()
                )
            })??;
        loop {
            let remaining = marked_processes(mark).map_err(|error| error.to_string())?;
            let elapsed = started.elapsed();
            if elapsed >= stop_limit {
                return Err(format!(
                    "stop timed out after {elapsed:?} for peer {pid} and detached PIDs {detached:?}. Still marked {remaining:?}"
                ));
            }
            if remaining.is_empty() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

fn peer_pid(events: &[StoredEvent]) -> Option<(u32, i64)> {
    events.iter().find_map(|row| match &row.event {
        WbEvent::Text { text, .. } => text.parse().ok().map(|pid| (pid, row.seq)),
        _ => None,
    })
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
