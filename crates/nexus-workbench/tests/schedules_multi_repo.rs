//! Schedules on a project whose folder is not a git repository but holds several. A run in a new worktree makes it
//! from the repository the schedule names (`repo`), as `start_session` does. With none named it starts in the folder:
//! a run never guesses. An agent may name one when it schedules, and changing it later turns the schedule off until
//! the person turns it on again.

use crate::support;

use std::path::{Path, PathBuf};

use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::schedules::agents::AgentSchedule;
use nexus_workbench::schedules::{RunStatus, Schedule, ScheduleInput, When, newer};
use nexus_workbench::{Limits, OrchCode};
use support::*;

/// A workbench over a project folder that is no repository, holding the repositories `api` and `web` (one commit on
/// `main` each).
fn multi(name: &str) -> Setup {
    let s = setup_with(name, Limits::default(), false, |config| config);
    for repo in ["api", "web"] {
        let path = folder(&s).join(repo);
        std::fs::create_dir_all(&path).unwrap_or_else(|e| panic!("{e}"));
        git(&path, &["init", "--quiet", "--initial-branch", "main"]);
        git(&path, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
    }
    s
}

fn folder(s: &Setup) -> PathBuf {
    s.root.join("repo")
}

fn input(project: &str, repo: Option<&str>) -> ScheduleInput {
    ScheduleInput {
        project_id: project.into(),
        title: Some("Nightly triage".into()),
        prompt: "Triage the new issues".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Subscription,
        worktree: true,
        repo: repo.map(String::from),
        when: When::Manual,
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    }
}

fn saved(s: &Setup, id: &str) -> Schedule {
    s.workbench
        .schedules()
        .unwrap_or_default()
        .into_iter()
        .map(|view| view.schedule)
        .find(|schedule| schedule.id == id)
        .unwrap_or_else(|| panic!("no schedule {id}"))
}

/// The repository whose worktree `dir` is: the folder holding its common `.git`.
fn repository_of(dir: &Path) -> PathBuf {
    let out = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let common = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    common.parent().map(Path::to_path_buf).unwrap_or(common)
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

async fn done(s: Setup) {
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_run_works_in_a_worktree_of_the_repository_the_schedule_names() {
    let s = multi("schedule-multi-named");
    let id = s
        .workbench
        .save_schedule(None, input(&s.project, Some(" web ")), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule
        .id;
    assert_eq!(saved(&s, &id).repo.as_deref(), Some("web"));
    let started = s
        .workbench
        .run_schedule_now(&id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    wait_for(&s.workbench, &started.id, |e| turn_ends(e).len() == 1).await;
    let worktree = thread(&s.workbench, &started.id)
        .worktree
        .unwrap_or_else(|| panic!("no worktree"));
    let path = PathBuf::from(&worktree.path);
    assert_eq!(path.parent(), Some(s.root.join("worktrees").join("web").as_path()));
    assert_eq!(real(&repository_of(&path)), real(&folder(&s).join("web")));
    let launch = launches_of(&s, &started.id).pop().unwrap_or_else(|| panic!("a launch"));
    assert_eq!(launch.cwd, path);
    assert_eq!(saved(&s, &id).runs[0].status, RunStatus::Started);
    done(s).await;
}

/// A schedule may name no repository: its runs then start in the folder
/// (`schedules::a_run_in_a_folder_of_repositories_starts_in_the_folder`). A name that is not one of the folder's
/// repositories is refused when it is saved, not left to fail at its time.
#[tokio::test]
async fn an_unknown_repository_is_refused_when_saved() {
    let s = multi("schedule-multi-none");
    let id = s
        .workbench
        .save_schedule(None, input(&s.project, None), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule
        .id;
    assert_eq!(saved(&s, &id).repo, None);
    let refused = s
        .workbench
        .save_schedule(Some(&id), input(&s.project, Some("notes")), None)
        .err()
        .unwrap_or_default();
    assert_eq!(refused, "notes is not a repository in this project's folder.");
    done(s).await;
}

/// `schedule_session` takes `repo` or none in a folder of several repositories, and refuses a name that is not one of
/// them. An agent's change of it turns the schedule off, as a change to anything else the person approved does.
#[tokio::test]
async fn an_agent_may_name_the_repository_and_changing_it_turns_the_schedule_off() {
    let s = multi("schedule-multi-agent");
    let lead = root(&s, new_root(&s.project, "Lead")).await;
    let ask = AgentSchedule {
        prompt: "Check the build".into(),
        title: None,
        when: When::Interval { minutes: 60 },
        agent: None,
        model: None,
        permission_mode: None,
        max_runs_per_day: None,
        catch_up: None,
        overlap: None,
        timeout_minutes: None,
        repo: None,
    };
    // None: each run starts in the folder.
    let in_folder = s
        .workbench
        .schedule_for(&lead.id, ask.clone())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(in_folder.schedule.repo, None);
    let refused = s
        .workbench
        .schedule_for(
            &lead.id,
            AgentSchedule {
                repo: Some("notes".into()),
                ..ask.clone()
            },
        )
        .await
        .err();
    assert_eq!(refused.map(|e| e.code), Some(OrchCode::BadInput));
    let view = s
        .workbench
        .schedule_for(
            &lead.id,
            AgentSchedule {
                repo: Some("api".into()),
                ..ask
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let id = view.schedule.id.clone();
    assert_eq!(view.schedule.repo.as_deref(), Some("api"));

    // The person turns it on in Settings.
    let mut on = saved(&s, &id);
    let settings = |schedule: &Schedule, repo: &str| ScheduleInput {
        project_id: schedule.project_id.clone(),
        title: Some(schedule.title.clone()),
        prompt: schedule.prompt.clone(),
        agent: schedule.agent,
        model: schedule.model.clone(),
        permission_mode: schedule.permission_mode,
        effort: schedule.effort,
        via: schedule.via,
        worktree: schedule.worktree,
        repo: Some(repo.into()),
        when: schedule.when.clone(),
        enabled: true,
        max_runs_per_day: Some(schedule.max_runs_per_day),
        catch_up: schedule.catch_up,
        overlap: schedule.overlap,
        timeout_minutes: schedule.timeout_minutes,
    };
    on = s
        .workbench
        .save_schedule(Some(&id), settings(&on, "api"), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule;
    assert!(on.enabled);
    // An agent's save that keeps the repository keeps it on; one that changes it turns it off.
    let kept = s
        .workbench
        .save_schedule(Some(&id), settings(&on, "api"), Some(lead.id.clone()))
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule;
    assert!(kept.enabled);
    let moved = s
        .workbench
        .save_schedule(Some(&id), settings(&on, "web"), Some(lead.id.clone()))
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule;
    assert!(!moved.enabled && moved.next_run_at.is_none(), "{moved:?}");
    assert_eq!(moved.repo.as_deref(), Some("web"));
    done(s).await;
}

/// A row an older Nexus wrote, with no `repo`, is read whole: not as one a newer Nexus wrote. A row with `repo` and a
/// field a newer Nexus added keeps both.
#[test]
fn an_older_row_without_a_repository_parses() {
    let old = r#"{"id":"s_1","projectId":"p","title":"Triage","prompt":"Triage","agent":"claude","model":null,
        "permissionMode":"acceptEdits","effort":null,"via":"subscription","worktree":true,
        "when":{"kind":"interval","minutes":60},"enabled":true,"maxRunsPerDay":12,"catchUp":true,"createdAt":1,
        "createdBy":null,"anchor":1,"nextRunAt":3600001,"day":0,"runsOnDay":0,"runs":[],"webhook":false}"#;
    let read = newer::read("s_1", "p", old);
    assert!(!read.newer && read.enabled, "{read:?}");
    assert_eq!(read.repo, None);
    assert!(read.extra.is_empty(), "{:?}", read.extra);

    let with_repo = old.replacen(
        "\"worktree\":true,",
        "\"worktree\":true,\"repo\":\"api\",\"later\":7,",
        1,
    );
    let read = newer::read("s_1", "p", &with_repo);
    assert!(!read.newer);
    assert_eq!(read.repo.as_deref(), Some("api"));
    assert_eq!(read.extra.get("later"), Some(&serde_json::json!(7)));
    assert!(!read.extra.contains_key("repo"));
    let written = serde_json::to_value(&read).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (written["repo"].clone(), written["later"].clone()),
        (serde_json::json!("api"), serde_json::json!(7))
    );

    // A row this build cannot read whole still lists its repository.
    let unreadable = with_repo.replacen("\"kind\":\"interval\"", "\"kind\":\"lunar\"", 1);
    let picked = newer::read("s_1", "p", &unreadable);
    assert!(picked.newer);
    assert_eq!(picked.repo.as_deref(), Some("api"));
}
