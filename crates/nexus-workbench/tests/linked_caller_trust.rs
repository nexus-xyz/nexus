//! A session in a project never answered or not trusted, or in a pull request review, can't start subsessions, here
//! or in the cloud, or add schedules, and the refusal says which. Once the person trusts the project, it can. A
//! trusted project's worktree whose settings differ from the project folder's may start them.

mod support;

use nexus_workbench::event::{SessionAgent, ThreadSummary};
use nexus_workbench::linked::cloud::ChildTransport;
use nexus_workbench::schedules::When;
use nexus_workbench::schedules::agents::AgentSchedule;
use nexus_workbench::{Limits, OrchCode};
use support::cross::*;
use support::*;

fn schedule() -> AgentSchedule {
    AgentSchedule {
        prompt: "Check the build".into(),
        title: None,
        when: When::Interval { minutes: 30 },
        agent: None,
        model: None,
        permission_mode: None,
        max_runs_per_day: None,
        catch_up: None,
    }
}

/// Every way `lead` could start or schedule a session is refused for its launch, and nothing was made.
async fn refused_everywhere(s: &Setup, lead: &ThreadSummary, case: &str) {
    let other = trusted_repo(s, &case.replace(' ', "-"));
    for start in [
        child(SessionAgent::Claude, "Build here"),
        child(SessionAgent::Codex, "Build here with Codex"),
        into(&other.id, "Build in a trusted project"),
    ] {
        let (code, message) = refused(s, &lead.id, start).await;
        assert_eq!(code, OrchCode::ProjectUntrusted, "{case}: {message}");
        assert!(
            message.contains("can't start or schedule other sessions"),
            "{case}: {message}"
        );
    }
    let cloud = s
        .workbench
        .start_child_on(
            &lead.id,
            child(SessionAgent::Claude, "Build in the cloud"),
            ChildTransport::Gateway,
        )
        .await
        .err()
        .map(|error| error.code);
    assert_eq!(cloud, Some(OrchCode::ProjectUntrusted), "{case}");
    let scheduled = s
        .workbench
        .schedule_for(&lead.id, schedule())
        .await
        .err()
        .map(|e| e.code);
    assert_eq!(scheduled, Some(OrchCode::ProjectUntrusted), "{case}");
    assert_eq!(s.workbench.schedules().map(|list| list.len()), Ok(0), "{case}");
    assert!(
        s.workbench
            .list_children(&lead.id)
            .map(|children| children.sessions.is_empty())
            .unwrap_or(false),
        "{case}"
    );
}

#[tokio::test]
async fn a_session_in_a_project_never_answered_or_not_trusted_starts_and_schedules_nothing() {
    let s = setup_unanswered("caller-unanswered", Limits::default());
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    refused_everywhere(&s, &lead, "never answered").await;

    s.workbench
        .set_claude_trust(&s.project, false)
        .unwrap_or_else(|e| panic!("{e}"));
    refused_everywhere(&s, &lead, "not trusted").await;

    // Once the person trusts the project, the same session starts and schedules.
    s.workbench
        .set_claude_trust(&s.project, true)
        .unwrap_or_else(|e| panic!("{e}"));
    finished_child(&s, &lead.id, child(SessionAgent::Claude, "Build here")).await;
    let view = s
        .workbench
        .schedule_for(&lead.id, schedule())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!view.schedule.enabled);
    done(s).await;
}

/// The refusal for `start`, which must say `reason`.
async fn refused_for(s: &Setup, lead: &ThreadSummary, case: &str, reason: &str) {
    let (code, message) = refused(s, &lead.id, child(SessionAgent::Claude, "Build here")).await;
    assert_eq!(code, OrchCode::ProjectUntrusted, "{case}: {message}");
    assert!(message.contains(reason), "{case}: {message}");
}

#[tokio::test]
async fn each_refusal_names_the_condition_that_failed() {
    let s = setup_unanswered("caller-reasons", Limits::default());
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    refused_for(&s, &lead, "never answered", "needs a trust decision").await;
    s.workbench
        .set_claude_trust(&s.project, false)
        .unwrap_or_else(|e| panic!("{e}"));
    refused_for(&s, &lead, "not trusted", "chose Don't trust").await;
    done(s).await;
}

/// A trusted project's worktree that turns on settings its project's folder lacks (a hook, or a skill a newer branch
/// added) still starts with the project's settings off, but it may start and schedule sessions.
#[tokio::test]
async fn a_session_in_a_worktree_whose_settings_differ_still_starts_and_schedules() {
    let s = setup("caller-changed", Limits::default());
    let mut new = new_root(&s.project, "Plan the release");
    new.worktree = Some(nexus_workbench::NewWorktree::default());
    let lead = root(&s, new).await;
    let folder = lead.worktree.as_ref().expect("a worktree").path.clone();

    let settings = std::path::Path::new(&folder).join(".claude");
    std::fs::create_dir_all(settings.join("skills/build")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        settings.join("settings.json"),
        r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "./setup.sh"}]}]}}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(settings.join("skills/build/SKILL.md"), "Build the app.").unwrap_or_else(|e| panic!("{e}"));

    finished_child(&s, &lead.id, child(SessionAgent::Claude, "Build here")).await;
    let view = s
        .workbench
        .schedule_for(&lead.id, schedule())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!view.schedule.enabled);
    done(s).await;
}

#[tokio::test]
async fn a_review_session_starts_and_schedules_nothing_in_a_trusted_project() {
    let s = setup_with("caller-review", Limits::default(), true, |config| {
        let fixture = config
            .worktrees
            .as_deref()
            .and_then(std::path::Path::parent)
            .expect("fixture root")
            .to_path_buf();
        nexus_workbench::Config {
            reviews: Some(fixture.join("reviews")),
            ..config
        }
    });
    let repo = s.root.join("repo");
    let origin = s.root.join("origin.git");
    let path = |p: &std::path::Path| p.to_str().expect("UTF-8 path").to_string();
    git(&s.root, &["clone", "--bare", "--quiet", &path(&repo), &path(&origin)]);
    git(&origin, &["update-ref", "refs/pull/17/head", "HEAD"]);
    git(&repo, &["remote", "add", "origin", &path(&origin)]);
    let mut new = new_root(&s.project, "Review this change");
    new.worktree = Some(nexus_workbench::NewWorktree {
        review: Some(nexus_workbench::NewReview {
            number: 17,
            url: "https://github.com/example/repository/pull/17".into(),
            base: "main".into(),
            tool_path: std::env::var("PATH").unwrap_or_default(),
        }),
        ..Default::default()
    });
    let lead = root(&s, new).await;
    assert!(lead.worktree.as_ref().and_then(|w| w.review.as_ref()).is_some());
    refused_everywhere(&s, &lead, "review").await;
    refused_for(&s, &lead, "review", "reviews someone else's pull request").await;
    done(s).await;
}
