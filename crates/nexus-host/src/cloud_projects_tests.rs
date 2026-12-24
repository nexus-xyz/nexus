use std::sync::atomic::{AtomicUsize, Ordering};

use nexus_client::ClientOptions;
use serde_json::json;

use super::*;
use crate::test_http::gateway_replies;

fn signed(url: &str, identity: &str) -> Signed {
    Signed {
        client: Client::new(ClientOptions::new(url)),
        scope: format!("{url}|org_1"),
        identity: Some(identity.into()),
    }
}

/// A Gateway that gives `answers` in order, each as (status, body).
async fn answers(answers: Vec<(u16, Value)>) -> String {
    let next = AtomicUsize::new(0);
    let (url, _requests) = gateway_replies(answers.len(), move |route, _| {
        assert_eq!(route, "GET /v1/projects/prj_1/instructions");
        answers[next.fetch_add(1, Ordering::Relaxed)].clone()
    })
    .await;
    url
}

fn refusal(code: &str) -> Value {
    json!({"error": {"code": code, "message": "No."}})
}

#[tokio::test]
async fn with_no_gateway_a_start_gets_the_last_text_of_its_own_sign_in_only() {
    let url = answers(vec![(200, json!({"text": "Use pnpm."}))]).await;
    let kept = Instructions::default();
    let first = kept.of(signed(&url, "ada"), "prj_1").await;
    assert_eq!((first.text.as_deref(), first.notice), (Some("Use pnpm."), None));

    // The stand-in answered its one request, so it is gone now.
    let again = kept.of(signed(&url, "ada"), "prj_1").await;
    assert_eq!(again.text.as_deref(), Some("Use pnpm."));
    assert!(again.notice.is_some_and(|notice| notice.contains("last gave")));

    let other = kept.of(signed(&url, "bob"), "prj_1").await;
    assert_eq!(other.text, None);
    assert!(other.notice.is_some_and(|notice| notice.contains("without")));
}

#[tokio::test]
async fn a_person_who_left_the_project_gets_no_old_text() {
    let url = answers(vec![
        (200, json!({"text": "Use pnpm."})),
        (404, refusal("project_not_found")),
    ])
    .await;
    let kept = Instructions::default();
    kept.of(signed(&url, "ada"), "prj_1").await;
    let refused = kept.of(signed(&url, "ada"), "prj_1").await;
    assert_eq!(refused.text, None);
    assert!(refused.notice.is_some());
    let gone = kept.of(signed(&url, "ada"), "prj_1").await;
    assert_eq!(gone.text, None, "the refusal took the kept text away");
}

#[tokio::test]
async fn a_gateway_with_no_instructions_route_says_nothing() {
    let url = answers(vec![(404, refusal("not_found"))]).await;
    let answer = Instructions::default().of(signed(&url, "ada"), "prj_1").await;
    assert_eq!(answer, CloudInstructions::default());
}

#[tokio::test]
async fn a_gateway_that_does_not_say_is_not_a_project_with_no_secrets() {
    let replies = [(200, json!({"data": []})), (404, refusal("not_found"))];
    let next = AtomicUsize::new(0);
    let (url, _requests) = gateway_replies(2, move |route, _| {
        assert_eq!(route, "GET /v1/projects/prj_1/secrets");
        replies[next.fetch_add(1, Ordering::Relaxed)].clone()
    })
    .await;
    assert_eq!(secret_names(signed(&url, "ada"), "prj_1").await, Some(Vec::new()));
    assert_eq!(secret_names(signed(&url, "ada"), "prj_1").await, None);
    // The stand-in is gone.
    assert_eq!(secret_names(signed(&url, "ada"), "prj_1").await, None);
}
