//! Caller trust checks for subsessions and schedules. Reviews keep their limits even in a trusted project.

mod support;

use std::path::Path;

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
    refused_for(&s, &lead, "not trusted", "You chose Don't trust").await;
    done(s).await;
}

#[tokio::test]
async fn an_unreadable_trust_answer_has_its_own_refusal() {
    let s = setup("caller-trust-read-error", Limits::default());
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("open fixture database");
    db.execute(
        "update project_claude_trust set trusted = 'invalid' where project_id = ?1",
        [&s.project],
    )
    .expect("write unreadable answer");

    let (code, message) = refused(&s, &lead.id, child(SessionAgent::Claude, "Build here")).await;
    assert_eq!(code, OrchCode::ProjectUntrusted);
    assert!(
        message.contains("could not read this project's trust answer"),
        "{message}"
    );
    let listed = s
        .workbench
        .list_projects(&lead.id, None, 50)
        .await
        .expect("list projects");
    assert_eq!(listed["projects"][0]["refusal"]["code"], "project_untrusted");
    assert_eq!(listed["projects"][0]["refusal"]["message"], message);
    done(s).await;
}

#[tokio::test]
async fn a_session_whose_project_is_gone_reports_project_not_open() {
    let s = setup("caller-project-gone", Limits::default());
    let lead = root(&s, new_root(&s.project, "Plan the release")).await;
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("open fixture database");
    db.execute("delete from projects where id = ?1", [&s.project])
        .expect("remove the project row without archiving the caller");

    let (code, message) = refused(&s, &lead.id, child(SessionAgent::Claude, "Build here")).await;
    assert_eq!(code, OrchCode::ProjectNotOpen);
    assert!(message.contains("no longer open in Nexus"), "{message}");
    done(s).await;
}

#[tokio::test]
async fn a_session_in_a_worktree_whose_settings_differ_still_starts_and_schedules() {
    let s = setup("caller-changed", Limits::default());
    let repo = s.root.join("repo");
    git(&repo, &["switch", "--quiet", "-c", "with-skill"]);
    let skill = ".claude/skills/build/SKILL.md";
    std::fs::create_dir_all(repo.join(".claude/skills/build")).expect("skill folder");
    std::fs::write(repo.join(skill), "Build the app.").expect("skill file");
    git(&repo, &["add", "--force", skill]);
    git(&repo, &["commit", "--quiet", "-m", "Add build skill"]);
    git(&repo, &["switch", "--quiet", "main"]);

    let mut new = new_root(&s.project, "Plan the release");
    new.worktree = Some(nexus_workbench::NewWorktree {
        base: Some("with-skill".into()),
        ..Default::default()
    });
    let lead = root(&s, new).await;
    let launches = launches_of(&s, &lead.id);
    let launch = launches.first().expect("lead launch");
    assert!(launch.args.windows(2).any(|args| args == ["--setting-sources", "user"]));

    finished_child(&s, &lead.id, child(SessionAgent::Claude, "Build here")).await;
    let view = s
        .workbench
        .schedule_for(&lead.id, schedule())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!view.schedule.enabled);
    done(s).await;
}

fn setup_reviews(name: &str) -> Setup {
    setup_with(name, Limits::default(), true, |config| {
        let fixture = config
            .worktrees
            .as_deref()
            .and_then(Path::parent)
            .expect("fixture root")
            .to_path_buf();
        nexus_workbench::Config {
            reviews: Some(fixture.join("reviews")),
            ..config
        }
    })
}

async fn review_session(s: &Setup, project_id: &str) -> ThreadSummary {
    let project = s.workbench.project(project_id).expect("review project");
    let repo = Path::new(&project.path);
    let origin = s.root.join("origin.git");
    let origin_path = origin.to_str().expect("origin path");
    git(&s.root, &["clone", "--bare", "--quiet", &project.path, origin_path]);
    git(&origin, &["update-ref", "refs/pull/17/head", "HEAD"]);
    git(repo, &["remote", "add", "origin", origin_path]);
    let mut new = new_root(project_id, "Review this change");
    new.worktree = Some(nexus_workbench::NewWorktree {
        review: Some(nexus_workbench::NewReview {
            number: 17,
            url: "https://github.com/example/repository/pull/17".into(),
            base: "main".into(),
            tool_path: std::env::var("PATH").unwrap_or_default(),
        }),
        ..Default::default()
    });
    root(s, new).await
}

const REVIEW_REASON: &str = "reviews someone else's pull request";

#[tokio::test]
async fn a_review_session_starts_and_schedules_nothing_in_a_trusted_project() {
    let s = setup_reviews("caller-review");
    let lead = review_session(&s, &s.project).await;
    assert!(lead.worktree.as_ref().and_then(|w| w.review.as_ref()).is_some());
    refused_everywhere(&s, &lead, "review").await;
    refused_for(&s, &lead, "review", REVIEW_REASON).await;
    done(s).await;
}

#[tokio::test]
async fn a_review_refusal_wins_when_the_project_has_no_trust_answer() {
    let s = setup_reviews("caller-unanswered-review");
    let project = repo(&s, "unanswered");
    let lead = review_session(&s, &project.id).await;
    refused_for(&s, &lead, "unanswered review", REVIEW_REASON).await;
    done(s).await;
}

#[tokio::test]
async fn a_fork_of_a_review_still_refuses_to_start_and_schedule_sessions() {
    let s = setup_reviews("caller-review-fork");
    let lead = review_session(&s, &s.project).await;
    s.workbench.changes(&lead.id, None).await.expect("review checkpoint");
    let fork = s.workbench.fork_thread(&lead.id, None).await.expect("fork review");
    assert_eq!(
        fork.worktree.as_ref().and_then(|w| w.review.as_ref()),
        lead.worktree.as_ref().and_then(|w| w.review.as_ref())
    );
    refused_everywhere(&s, &fork, "review fork").await;
    refused_for(&s, &fork, "review fork", REVIEW_REASON).await;
    done(s).await;
}
