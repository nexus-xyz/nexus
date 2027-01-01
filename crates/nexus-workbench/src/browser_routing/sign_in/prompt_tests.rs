use nexus_protocol::turns::PromptKind;

use super::*;
use crate::browser_routing::sign_in::Callback;
use crate::tool_policy::ask_tests::{SESSION, approvals, workbench};

fn page() -> Open {
    Open {
        url: "https://github.com/login/oauth/authorize?redirect_uri=http://127.0.0.1:4100/cb".into(),
        site: "github.com".into(),
        callback: Some(Callback {
            port: 4100,
            path: "/cb".into(),
        }),
    }
}

#[test]
fn a_page_prompt_opens_and_closes_with_no_running_agent() {
    let (wb, _live) = workbench("default");
    wb.inner.live.lock().expect("the agents").clear();

    wb.open_page_prompt(SESSION, "si_1", &page(), "Sign in on github.com.".into())
        .expect("it opens");
    let prompts = wb.open_prompts(SESSION).expect("the prompts");
    let [prompt] = prompts.as_slice() else {
        panic!("one prompt: {prompts:?}");
    };
    assert_eq!(prompt.request_id, "si_1");
    assert_eq!(prompt.kind, PromptKind::Ui);
    assert_eq!(prompt.feature.as_ref().map(|feature| feature.as_str()), Some("signIn"));

    wb.close_page_prompt(SESSION, "si_1", Decision::Allow)
        .expect("it closes");
    assert!(wb.open_prompts(SESSION).expect("the prompts").is_empty());
    let logged = serde_json::to_string(&approvals(&wb)).expect("the log");
    assert!(logged.contains("\"tool\":\"open\""), "{logged}");
}
