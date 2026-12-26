//! The switch "send the agent the message on its own", turned on after the watch read something to fix.

use super::*;

/// The session with a watch, and a stand-in `gh` that says what the test last put.
struct Pull {
    fake: Fake,
    watch: Watch,
    folder: std::path::PathBuf,
}

impl Drop for Pull {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn check(run: u64, conclusion: &str) -> Value {
    json!({"__typename": "CheckRun", "name": format!("test {run}"), "status": "COMPLETED",
        "conclusion": conclusion, "detailsUrl": link(run)})
}

fn link(run: u64) -> String {
    format!("https://github.com/example/repo/actions/runs/{run}")
}

impl Pull {
    /// Read once with nothing wrong: what comes after is news.
    async fn new() -> Pull {
        let folder = std::env::temp_dir().join(format!("nexus-late-switch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).expect("folder");
        let script = format!("#!/bin/sh\ncat '{}'\n", folder.join("pull.json").display());
        nexus_workbench::process::write_fake_script(&folder.join("gh"), &script);
        let fake = Fake::in_folder(settings(true, false), Some(folder.clone()));
        let mut pull = Pull {
            fake,
            watch: Watch::default(),
            folder,
        };
        pull.reads(&[], json!({})).await;
        pull
    }

    /// The watch reads the pull request with these `checks`, and `more` of its fields.
    async fn reads(&mut self, checks: &[Value], more: Value) {
        let mut said = json!({"number": 7, "title": "Fix the thing", "url": MERGED, "state": "OPEN", "isDraft": false,
            "mergeable": "MERGEABLE", "statusCheckRollup": checks});
        let fields = said.as_object_mut().expect("fields");
        fields.extend(more.as_object().expect("fields").clone());
        std::fs::write(self.folder.join("pull.json"), said.to_string()).expect("written");
        let next = tick(&self.fake, "s1", &mut self.watch).await;
        assert!(next.is_some(), "the watch goes on");
        let state = registry(&self.fake).expect("registry").states["s1"].clone();
        assert_eq!(state.problem, None, "the read worked");
    }

    fn switch(&self, on: bool) {
        set_auto(&self.fake, "s1", on).expect("saved");
    }

    fn queued(&self) -> Vec<(String, Option<String>)> {
        self.fake.0.queued.lock().expect("lock").clone()
    }

    fn writes(&self, text: String) {
        let mut written = self.fake.0.written.lock().expect("lock");
        written.push((nexus_workbench::now_ms(), text));
    }

    fn needs_you(&self) -> bool {
        registry(&self.fake).expect("registry").states["s1"].needs_you
    }
}

#[tokio::test]
async fn a_check_that_failed_before_the_switch_goes_to_the_agent_once() {
    let mut pull = Pull::new().await;
    let red = [check(1, "FAILURE")];
    pull.reads(&red, json!({})).await;
    assert_eq!(
        *pull.fake.0.told.lock().expect("lock"),
        [false],
        "told with the switch off"
    );
    assert!(pull.queued().is_empty());
    assert!(pull.needs_you());

    pull.switch(true);
    pull.reads(&red, json!({})).await;
    let queued = pull.queued();
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert!(queued[0].0.contains(&link(1)), "{queued:?}");
    let key = format!("pullRequestNews\n{MERGED}\n{}", link(1));
    assert_eq!(
        queued[0].1.as_deref(),
        Some(&*key),
        "the key an app makes too (docs/protocol)"
    );
    assert!(!pull.needs_you(), "the agent has it");

    pull.reads(&red, json!({})).await;
    pull.switch(false);
    pull.switch(true);
    pull.reads(&red, json!({})).await;
    assert_eq!(pull.queued().len(), 1, "once");
    assert_eq!(pull.fake.0.told.lock().expect("lock").len(), 1, "it is no news again");
}

#[tokio::test]
async fn what_is_no_longer_true_does_not_go() {
    let mut pull = Pull::new().await;
    pull.reads(&[check(1, "FAILURE")], json!({})).await;
    // A push: its run passes.
    pull.switch(true);
    pull.reads(&[check(2, "SUCCESS")], json!({})).await;
    assert!(pull.queued().is_empty(), "the failure was of an earlier head");
}

#[tokio::test]
async fn what_the_agent_got_from_the_person_or_an_app_does_not_go_again() {
    let red = [check(1, "FAILURE"), check(2, "FAILURE")];
    // An app that knows no key, or the person in their own words: the pull request, and the check by name or by link.
    let mut pull = Pull::new().await;
    pull.reads(&red, json!({})).await;
    pull.writes(format!(
        "Fix pull request #7 ({MERGED}).\n\nThese checks failed:\n- `test 1`"
    ));
    pull.switch(true);
    pull.reads(&red, json!({})).await;
    let queued = pull.queued();
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert!(
        !queued[0].0.contains(&link(1)) && queued[0].0.contains(&link(2)),
        "{queued:?}"
    );

    let mut pull = Pull::new().await;
    pull.reads(&red, json!({})).await;
    pull.writes(format!("Look at {} and {}", link(1), link(2)));
    pull.switch(true);
    pull.reads(&red, json!({})).await;
    assert!(pull.queued().is_empty());
    assert!(!pull.needs_you(), "the agent has it");

    // "Send to agent".
    let mut pull = Pull::new().await;
    pull.reads(&red, json!({})).await;
    sent(&pull.fake, "s1");
    pull.switch(true);
    pull.reads(&red, json!({})).await;
    assert!(pull.queued().is_empty());
}

#[tokio::test]
async fn a_new_failure_lists_the_one_before_so_that_one_does_not_go_again() {
    let mut pull = Pull::new().await;
    pull.reads(&[check(1, "FAILURE")], json!({})).await;
    pull.switch(true);
    pull.reads(&[check(1, "FAILURE"), check(2, "FAILURE")], json!({})).await;
    let queued = pull.queued();
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert!(
        queued[0].0.contains(&link(1)) && queued[0].0.contains(&link(2)),
        "{queued:?}"
    );
}

#[tokio::test]
async fn a_review_and_a_conflict_go_apart_from_the_checks_and_a_strangers_review_never() {
    let review = |id: &str, by: &str, role: &str| {
        json!({"id": id, "author": {"login": by}, "authorAssociation": role, "state": "CHANGES_REQUESTED",
            "body": format!("Words of {by}")})
    };
    let reviews = [review("r1", "ada", "MEMBER"), review("r2", "eve", "NONE")];
    let more = |mergeable: &str| json!({"latestReviews": reviews, "mergeable": mergeable});
    let red = [check(1, "FAILURE")];
    let mut pull = Pull::new().await;
    pull.reads(&red, more("CONFLICTING")).await;
    pull.switch(true);
    // The host works the conflict out again: only the check is sure.
    pull.reads(&red, more("UNKNOWN")).await;
    assert_eq!(pull.queued().len(), 1);
    pull.reads(&red, more("CONFLICTING")).await;
    let queued = pull.queued();
    assert_eq!(queued.len(), 2, "{queued:?}");
    let (text, key) = &queued[1];
    assert!(
        text.contains("Words of ada") && text.contains("merge conflicts"),
        "{text}"
    );
    assert!(!text.contains("eve") && !text.contains(&link(1)), "{text}");
    assert_ne!(
        *key, queued[0].1,
        "an app that sends the checks does not take the review with them"
    );
}
