//! Whose pull requests a call reaches and who may call, over a connection. Then what `gh` is asked and what its answers
//! become, with a stand-in for it: `nexus_pull_requests::pull_page` has the rules of a merge.

use std::sync::Arc;

use nexus_protocol::conformance::AsyncTarget;
use nexus_protocol::ops::{self, Level};
use serde_json::{Value, json};

use super::super::conformance_tests::{Host, SCOPE, on_a_still_clock};
use super::super::watch_tests::{call, frame, host};
use crate::app_relay::AppRelay;

const PULL: &str = "https://github.com/owner/name/pull/7";
const OTHER: &str = "https://github.com/owner/other/pull/8";

/// Each operation, with arguments that would do something.
fn calls(url: &str) -> [(&'static str, Value); 3] {
    let change = json!({"kind": "comment", "body": "Ready."});
    [
        ("getPullRequest", json!({"session": "a", "url": url})),
        (
            "changePullRequest",
            json!({"session": "a", "url": url, "change": change, "idempotencyKey": "k1"}),
        ),
        (
            "mergePullRequest",
            json!({"session": "a", "url": url, "head": "c0ffee1", "how": "now", "method": "squash", "idempotencyKey": "k2"}),
        ),
    ]
}

async fn link(host: &mut Host, session: &str, url: &str) {
    let change = json!({"kind": "attach", "urls": [url]});
    let args = json!({"session": session, "change": change, "idempotencyKey": url});
    let linked = call(host, "changeSessionPullRequests", args).await;
    assert_eq!(linked["ok"]["pullRequests"], json!([{ "url": url }]), "{linked}");
}

/// The person's sign-in reaches every repository of theirs, so a call names only what the session has.
#[test]
fn a_call_reaches_no_pull_request_but_the_sessions_own() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let latest = call(&mut host, "getPullRequest", json!({"session": "a"})).await;
        assert_eq!(latest["error"]["code"], "pull_request_not_found", "{latest}");
        link(&mut host, "a", PULL).await;
        link(&mut host, "b", OTHER).await;
        for (name, args) in calls(OTHER) {
            let refused = call(&mut host, name, args).await;
            assert_eq!(refused["error"]["code"], "pull_request_not_found", "{name}: {refused}");
            assert_eq!(refused["error"]["param"], "url");
        }
    });
}

#[test]
fn a_merge_request_of_gitlab_is_unsupported() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        std::fs::create_dir_all(host.folder().join(".git")).expect("a repository");
        std::fs::write(host.folder().join(".git/config"), "[nexus]\n\thost = gitlab\n").expect("its config");
        let url = "https://gitlab.com/owner/name/-/merge_requests/7";
        link(&mut host, "a", url).await;
        let refused = call(&mut host, "getPullRequest", json!({"session": "a"})).await;
        assert_eq!(refused["error"]["code"], "code_host_failed", "{refused}");
        assert_eq!(refused["error"]["nexus"]["reason"], "unsupported");
    });
}

/// What an agent holds is the credential of its tools. It opens no connection of an app, so it merges nothing. No tool
/// and no app action offers these operations either, and a third-party token cannot have them.
#[test]
fn an_agent_and_what_it_holds_are_refused() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        link(&mut host, "a", PULL).await;
        let relay = AppRelay::bind(host.server.hub.clone(), Arc::new(Default::default)).expect("the agents' socket");
        let held = relay.grant("a", SCOPE, "run", "me");
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": held}})).await;
        let refused = frame(&mut host).await;
        assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        relay.close();
    });
    let mut offered = 0;
    for entry in ops::TABLE
        .iter()
        .filter(|entry| entry.info.feature == Some("pullRequests"))
    {
        assert_eq!((entry.info.level, entry.info.scope), (Level::Internal, None));
        offered += 1;
    }
    assert_eq!(offered, calls(PULL).len());
    let tools = nexus_workbench::app_tools::pull_watch_tool_definitions();
    let tools = tools.iter().map(|tool| tool["name"].as_str().expect("a name"));
    let writes = |name: &str| {
        ["merge", "resolve", "comment", "reply"]
            .iter()
            .any(|word| name.contains(word))
    };
    assert_eq!(tools.filter(|name| writes(name)).count(), 0);
}

#[cfg(unix)]
mod with_a_stand_in {
    use nexus_protocol::pull_requests::{MergeHow, MergeMethod, PullRequestChange};
    use nexus_pull_requests::pull_page::Session;
    use serde_json::{Value, json};

    use super::super::{change, merge, read_page};
    use super::PULL;

    /// A folder with a `gh` that answers its reads with these, writes each call to `calls`, and does every write.
    struct StandIn {
        folder: tempfile::TempDir,
    }

    impl StandIn {
        fn new(view: &Value, details: &Value) -> StandIn {
            let folder = tempfile::tempdir().expect("a folder");
            let write = |name: &str, text: String| {
                let path = folder.path().join(name);
                std::fs::write(&path, text).expect("written");
                path
            };
            write("view.json", view.to_string());
            write("details.json", details.to_string());
            let at = folder.path().display();
            let gh = folder.path().join("gh");
            let script = format!(
                "#!/bin/sh\ncase \"$*\" in\n\"pr view\"*) cat '{at}/view.json' ;;\n*reviewThreads*) cat '{at}/details.json' ;;\n*) printf '%s\\n' \"$*\" >> '{at}/calls'; echo '{{\"data\":{{}}}}' ;;\nesac\n"
            );
            nexus_workbench::process::write_fake_script(&gh, &script);
            StandIn { folder }
        }

        fn at(&self) -> Session {
            Session {
                folder: self.folder.path().to_path_buf(),
                path: format!("{}:/usr/bin:/bin", self.folder.path().display()),
                target: PULL.into(),
            }
        }

        fn writes(&self) -> Vec<String> {
            let calls = std::fs::read_to_string(self.folder.path().join("calls")).unwrap_or_default();
            calls.lines().map(str::to_owned).collect()
        }
    }

    fn view() -> Value {
        json!({
            "number": 7, "title": "Faster start", "url": PULL, "state": "OPEN", "isDraft": false,
            "headRefName": "feat", "baseRefName": "main", "mergeable": "MERGEABLE", "reviewDecision": "APPROVED",
            "statusCheckRollup": [
                {"name": "tests", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "https://ci.invalid/1"},
                {"name": "lint", "status": "COMPLETED", "conclusion": "TIMED_OUT"},
                {"name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED"},
                {"name": "bench", "status": "QUEUED"},
            ],
            "latestReviews": [
                {"id": "R_1", "author": {"login": "ana"}, "state": "APPROVED", "body": "", "submittedAt": "2026-12-23T10:00:00Z"},
            ],
        })
    }

    fn details(head: &str) -> Value {
        let thread = |id: &str, resolved: bool| {
            json!({
                "id": id, "isResolved": resolved, "isOutdated": false, "path": "a.txt", "line": 3,
                "viewerCanReply": true, "viewerCanResolve": !resolved, "viewerCanUnresolve": resolved,
                "comments": {"nodes": [{"id": "C_1", "author": {"login": "ana"}, "body": "Why?", "createdAt": "2026-12-23T11:00:00+01:00"}]},
            })
        };
        let required = json!([{"__typename": "CheckRun", "name": "tests", "isRequired": true}]);
        json!({"data": {"repository": {
            "mergeCommitAllowed": true, "squashMergeAllowed": true, "rebaseMergeAllowed": false,
            "autoMergeAllowed": true, "viewerDefaultMergeMethod": "SQUASH",
            "pullRequest": {
                "headRefOid": head, "mergeStateStatus": "CLEAN", "isMergeQueueEnabled": false, "isInMergeQueue": false,
                "comments": {"nodes": [{"id": "IC_1", "author": {"login": "bo"}, "body": "Nice.", "createdAt": "soon"}]},
                "commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": required}}}}]},
                "reviewThreads": {"nodes": [thread("T_1", false), thread("T_2", true)]},
            },
        }}})
    }

    #[tokio::test]
    async fn a_page_has_the_checks_the_reviews_the_talk_and_the_merge() {
        let gh = StandIn::new(&view(), &details("c0ffee1"));
        let page = read_page(&gh.at()).await.expect("a page");
        let page = serde_json::to_value(page).expect("JSON");
        assert_eq!(
            page["pullRequest"],
            json!({
                "url": PULL, "codeHost": "github", "number": 7, "title": "Faster start", "state": "open",
                "branch": "feat", "base": "main", "review": "approved", "conflicts": false,
                "checks": [
                    {"name": "tests", "state": "passed", "url": "https://ci.invalid/1", "required": true},
                    {"name": "lint", "state": "failed"},
                    {"name": "docs", "state": "skipped"},
                    {"name": "bench", "state": "pending"},
                ],
                "reviews": [{"id": "R_1", "author": "ana", "state": "approved", "body": "", "at": "2026-12-23T10:00:00.000Z"}],
            })
        );
        assert_eq!(
            page["comments"],
            json!([{"id": "IC_1", "author": "bo", "body": "Nice."}])
        );
        let threads = page["threads"].as_array().expect("threads");
        assert_eq!(threads[0]["comments"][0]["at"], "2026-12-23T10:00:00.000Z");
        // A resolved thread can be opened again.
        for (thread, resolved) in threads.iter().zip([false, true]) {
            assert_eq!(
                (&thread["resolved"], &thread["canResolve"]),
                (&json!(resolved), &json!(true))
            );
        }
        assert_eq!(
            page["merge"],
            json!({"how": "now", "blocked": [], "methods": ["merge", "squash"], "method": "squash"})
        );
    }

    #[tokio::test]
    async fn a_merge_needs_the_head_and_the_way_the_person_saw() {
        let gh = StandIn::new(&view(), &details("c0ffee1"));
        let at = gh.at();
        for (head, how, method, code) in [
            ("0ld", MergeHow::Now, MergeMethod::Squash, "pull_request_changed"),
            (
                "c0ffee1",
                MergeHow::Automatic,
                MergeMethod::Squash,
                "pull_request_changed",
            ),
            ("c0ffee1", MergeHow::Now, MergeMethod::Rebase, "merge_blocked"),
            ("c0ffee1", MergeHow::Now, MergeMethod::from("admin"), "merge_blocked"),
            (
                "c0ffee1",
                MergeHow::from("soon"),
                MergeMethod::Squash,
                "invalid_request",
            ),
        ] {
            let refused = merge(&at, head, how, &method).await.expect_err("refused");
            assert_eq!(refused.code, code, "{refused:?}");
        }
        assert!(gh.writes().is_empty());
        merge(&at, "c0ffee1", MergeHow::Now, &MergeMethod::Squash)
            .await
            .expect("merged");
        assert_eq!(
            gh.writes(),
            [format!("pr merge {PULL} --squash --match-head-commit c0ffee1")]
        );
    }

    #[tokio::test]
    async fn each_change_goes_to_the_host_once() {
        let gh = StandIn::new(&view(), &details("c0ffee1"));
        let (thread, body) = ("T_1".to_owned(), "Done.".to_owned());
        for (what, sent) in [
            (PullRequestChange::Comment { body: body.clone() }, "pr comment"),
            (
                PullRequestChange::Reply {
                    thread: thread.clone(),
                    body,
                },
                "addPullRequestReviewThreadReply",
            ),
            (
                PullRequestChange::Resolve { thread: thread.clone() },
                "{resolveReviewThread",
            ),
            (PullRequestChange::Reopen { thread }, "{unresolveReviewThread"),
            (PullRequestChange::StopAutomaticMerge, "--disable-auto"),
        ] {
            let before = gh.writes().len();
            change(&gh.at(), what).await.expect("done");
            let writes = gh.writes();
            assert_eq!(writes.len(), before + 1, "{sent}");
            assert!(writes[before].contains(sent), "{sent}: {writes:?}");
        }
        let empty = change(&gh.at(), PullRequestChange::Comment { body: " ".into() }).await;
        let empty = empty.expect_err("refused");
        assert_eq!(
            (empty.code.as_str(), empty.param.as_deref()),
            ("invalid_request", Some("change"))
        );
    }

    #[tokio::test]
    async fn no_gh_on_the_computer_says_so() {
        let folder = tempfile::tempdir().expect("a folder");
        let at = Session {
            folder: folder.path().to_path_buf(),
            path: folder.path().display().to_string(),
            target: PULL.into(),
        };
        let refused = read_page(&at).await.expect_err("no gh");
        assert_eq!(refused.code, "code_host_failed");
        assert_eq!(refused.nexus.expect("details")["reason"], "notInstalled");
    }
}
