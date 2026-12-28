use std::sync::atomic::{AtomicUsize, Ordering};

use futures::future::BoxFuture;

use super::*;
use crate::clone::{HistoryAfterSetup, deepen_in_background};

fn auth(token: &str) -> GithubAuth {
    GithubAuth::new(token).unwrap_or_else(|| panic!("plain"))
}

/// A withdrawn grant leaves the history fetch no token of the setup's, and is not asked again. A failed ask is: the
/// history still arrives when Gateway does not answer for a moment.
#[test]
fn a_failed_ask_is_made_again_and_a_withdrawn_grant_is_not() {
    let asks = AtomicUsize::new(0);
    let answer = |answers: &[Result<&str, TokenError>]| {
        asks.store(0, Ordering::SeqCst);
        new_token(|| {
            let ask = asks.fetch_add(1, Ordering::SeqCst).min(answers.len() - 1);
            answers[ask].clone().map(String::from)
        })
    };
    let failed = || Err(TokenError::Failed("timeout".into()));
    let withdrawn = || Err(TokenError::Withdrawn("ended".into()));
    assert_eq!(answer(&[failed(), failed(), Ok("ghs_new")]), Some(auth("ghs_new")));
    assert_eq!(asks.load(Ordering::SeqCst), 3);
    assert_eq!(answer(&[withdrawn(), Ok("ghs_new")]), None);
    assert_eq!(asks.load(Ordering::SeqCst), 1);
    assert_eq!(answer(&[failed()]), None, "it gives up");
    assert_eq!(asks.load(Ordering::SeqCst), 1 + ASK_AGAIN.len());
}

/// A token for a repository goes only to GitHub's https remote of that repository, alone.
#[test]
fn a_machine_token_goes_only_to_its_own_repository() {
    assert!(origin_is("https://github.com/Acme/Web.git", "acme/web"));
    assert!(origin_is("https://github.com/acme/web\n", "acme/web"));
    assert!(!origin_is("https://github.com/acme/api", "acme/web"));
    assert!(!origin_is(
        "https://github.com/acme/web\nhttps://example.com/x",
        "acme/web"
    ));
    assert!(!origin_is("git@github.com:acme/web.git", "acme/web"));
}

/// Counts its asks; answers after `wait`.
struct Counting {
    asked: AtomicUsize,
    wait: Duration,
}

impl TokenSource for Counting {
    fn token(&self) -> BoxFuture<'static, Result<String, TokenError>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let wait = self.wait;
        Box::pin(async move {
            tokio::time::sleep(wait).await;
            Ok("ghs_new".to_string())
        })
    }
}

fn counting(wait: Duration) -> Arc<Counting> {
    Arc::new(Counting {
        asked: AtomicUsize::new(0),
        wait,
    })
}

fn git(dir: &Path, args: &[&str]) {
    let done = crate::process::command("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .status()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(done.success(), "git {args:?}");
}

fn shallow(dest: &Path) -> bool {
    let out = crate::process::command("git")
        .arg("-C")
        .arg(dest)
        .args(["rev-parse", "--is-shallow-repository"])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    match String::from_utf8_lossy(&out.stdout).trim() {
        "true" => true,
        "false" => false,
        other => panic!("git did not say: {other:?}"),
    }
}

/// When the setup ends, a clone's history fetch asks the token source of the repository that cloned into its folder
/// for a new token, and the history arrives.
#[tokio::test(flavor = "multi_thread")]
async fn the_history_fetch_asks_a_new_token_when_the_setup_ends() {
    let root = std::env::temp_dir().join(format!("wb-history-token-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let origin = root.join("origin");
    std::fs::create_dir_all(&origin).unwrap_or_else(|e| panic!("{e}"));
    git(&origin, &["init", "--quiet", "--initial-branch", "main"]);
    git(&origin, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
    git(&origin, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
    let source = format!("file://{}", origin.display());
    git(
        &root,
        &[
            "clone",
            "--quiet",
            "--depth=1",
            "--single-branch",
            "--no-tags",
            &source,
            "web",
        ],
    );
    let dest = root.join("web");
    assert!(shallow(&dest));

    let path = std::env::var("PATH").unwrap_or_default();
    let asked = counting(Duration::ZERO);
    let tokens = HistoryTokens::new(vec![HistoryToken {
        folder: dest.clone(),
        repo: "acme/web".into(),
        source: asked.clone(),
    }]);
    let setup = HistoryAfterSetup::new(vec![dest.clone()], &path).with_tokens(tokens);
    deepen_in_background(dest.clone(), path.clone(), false, Some(auth("ghs_cloned")));
    drop(setup);
    tokens_asked(Duration::from_secs(10)).await;
    assert_eq!(
        asked.asked.load(Ordering::SeqCst),
        1,
        "the setup's end asks for a new token"
    );

    let until = Instant::now() + Duration::from_secs(60);
    while shallow(&dest) && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!shallow(&dest), "the history arrives with the new token");
    let _ = std::fs::remove_dir_all(&root);
}

/// The grant's end waits for a slow ask no longer than its limit.
#[tokio::test(flavor = "multi_thread")]
async fn the_wait_for_the_asks_ends_at_its_limit() {
    let slow = counting(Duration::from_secs(5));
    let missing = std::env::temp_dir().join(format!("wb-history-slow-{}", std::process::id()));
    ask_then_deepen(missing, String::new(), false, slow.clone());
    let started = Instant::now();
    tokens_asked(Duration::from_millis(300)).await;
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(300),
        "it waited for the ask: {waited:?}"
    );
    assert!(
        waited < Duration::from_secs(3),
        "it did not wait for the slow answer: {waited:?}"
    );
}
