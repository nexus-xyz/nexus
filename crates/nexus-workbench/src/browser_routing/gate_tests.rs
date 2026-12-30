//! The browser's gate in a workbench, against a fake browser that keeps the protocol: it refuses a page whose host has
//! no yes, asks for a purchase to be confirmed, and may move its tab to another site. The person answers through
//! `answer_approval`, as every app does (the desktop, the phone, a remote host).

use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::browser_routing::purchase;
use crate::event::{Decision, WbEvent};
use crate::store::Store;
use crate::tool_policy::ask_tests::{SESSION, approvals, workbench, workbench_on};

/// A browser with one tab, as the app's and a machine's keep the protocol.
struct Fake {
    url: Mutex<String>,
    /// Where a click moves the tab.
    click_to: Option<String>,
    /// What the clicked control says, for the purchase check.
    control: Mutex<String>,
    calls: Mutex<Vec<Value>>,
}

impl Fake {
    fn on(url: &str) -> Fake {
        Fake {
            url: Mutex::new(url.into()),
            click_to: None,
            control: Mutex::new("Buy now".into()),
            calls: Mutex::default(),
        }
    }

    fn calls(&self) -> Vec<Value> {
        self.calls.lock().expect("calls").clone()
    }

    async fn act(&self, tool: &str, args: Value) -> Result<Value> {
        self.calls.lock().expect("calls").push(args.clone());
        let gate = &args[GATE_FIELD];
        let allowed = |url: &str| {
            gate["all"] == true
                || site::host_of(url).is_some_and(|host| {
                    gate["hosts"]
                        .as_array()
                        .is_some_and(|hosts| hosts.iter().any(|one| one == host.as_str()))
                })
        };
        let target = match tool {
            "browser_open" => args["url"].as_str().unwrap_or_default().to_owned(),
            _ => self.url.lock().expect("url").clone(),
        };
        if !allowed(&target) {
            return Ok(json!({REPLY_FIELD: "site", "url": target, "done": false}));
        }
        let control = self.control.lock().expect("control").clone();
        match &gate["purchase"] {
            Value::String(word) if word == "check" => {
                return Ok(json!({REPLY_FIELD: "purchase", "url": target, "control": control}));
            }
            Value::String(word) if word == "unsaid" && purchase::looks_like_purchase(&control) => {
                return Err(purchase::UNSAID.into());
            }
            Value::Object(confirmed) if confirmed["confirmed"] != control.as_str() => {
                return Err("The page changed after the person said yes, so nothing was bought.".into());
            }
            _ => {}
        }
        *self.url.lock().expect("url") = target.clone();
        if tool == "browser_click"
            && let Some(to) = &self.click_to
        {
            *self.url.lock().expect("url") = to.clone();
            if !allowed(to) {
                return Ok(json!({REPLY_FIELD: "site", "url": to, "done": true, "result": {"tab": "t1"}}));
            }
            return Ok(json!({"tab": "t1", "url": to, "text": "the new page"}));
        }
        Ok(json!({"tab": "t1", "url": target, "text": "the page"}))
    }
}

fn browse<'a>(
    wb: &'a Workbench,
    fake: &'a Fake,
    tool: &'a str,
    args: Value,
) -> impl Future<Output = Result<Value>> + 'a {
    wb.browse(SESSION, tool, args, move |args| fake.act(tool, args))
}

/// Answers the next asks of Nexus's in the session, in order: each decision and the suggestion picked with it.
async fn answers(wb: &Workbench, live: &crate::Live, each: Vec<(Decision, Option<Value>)>) {
    for (decision, remember) in each {
        let request = loop {
            let open = live
                .state()
                .pending
                .iter()
                .find(|(_, asked)| asked.nexus.is_some())
                .map(|(request, _)| request.clone());
            match open {
                Some(request) => break request,
                None => tokio::task::yield_now().await,
            }
        };
        wb.answer_approval(SESSION, &request, decision, None, remember, None)
            .expect("the answer");
    }
}

/// The asks the session showed: each one's description and its suggestions' labels.
fn asked(wb: &Workbench) -> Vec<(String, Vec<String>)> {
    approvals(wb)
        .into_iter()
        .filter_map(|event| match event {
            WbEvent::Approval {
                description,
                suggestions,
                feature,
                ..
            } => {
                assert_eq!(feature, None, "every app can allow it");
                let labels = suggestions.into_iter().map(|one| one.label).collect();
                Some((description.unwrap_or_default(), labels))
            }
            _ => None,
        })
        .collect()
}

fn session() -> Option<Value> {
    Some(json!(crate::tool_policy::ask::FOR_SESSION))
}

fn project(site: &str) -> Option<Value> {
    Some(always(&site::site_of(&format!("https://{site}/")).expect("a site")).raw)
}

#[test]
fn the_mode_says_what_a_site_without_a_yes_does() {
    use PermissionMode::*;
    let looks = [
        "browser_read",
        "browser_screenshot",
        "browser_tabs",
        "browser_console",
        "browser_open",
        "browser_new_tab",
        "browser_back",
        "browser_forward",
        "browser_reload",
    ];
    for tool in looks {
        for mode in [Plan, Default, AcceptEdits] {
            assert_eq!(site_gate(mode, tool), Gate::Ask, "{mode:?} {tool}");
        }
        for mode in [Auto, BypassPermissions] {
            assert_eq!(site_gate(mode, tool), Gate::Run, "{mode:?} {tool}");
        }
    }
    for tool in DRIVES {
        assert!(matches!(site_gate(Plan, tool), Gate::Refuse(_)), "{tool}");
        for mode in [Default, AcceptEdits] {
            assert_eq!(site_gate(mode, tool), Gate::Ask, "{mode:?} {tool}");
        }
        for mode in [Auto, BypassPermissions] {
            assert_eq!(site_gate(mode, tool), Gate::Run, "{mode:?} {tool}");
        }
    }
}

#[tokio::test]
async fn auto_and_full_access_use_every_site_without_an_ask() {
    for mode in ["auto", "bypassPermissions"] {
        let (wb, live) = workbench(mode);
        let fake = Fake::on("about:blank");
        let opened = browse(&wb, &fake, "browser_open", json!({"url": "https://shop.example.com/"}))
            .await
            .expect("opened");
        assert_eq!(opened["text"], "the page", "{mode}");
        assert!(live.state().pending.is_empty(), "{mode}: no ask");
        assert_eq!(fake.calls()[0][GATE_FIELD]["all"], true);
    }
}

#[tokio::test]
async fn manual_asks_once_for_a_site_and_allow_holds_for_this_call_only() {
    let (wb, live) = workbench("default");
    let fake = Fake::on("about:blank");
    let call = browse(&wb, &fake, "browser_open", json!({"url": "https://shop.example.com/"}));
    let (opened, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::Allow, None)]));
    assert_eq!(opened.expect("opened")["text"], "the page");
    let calls = fake.calls();
    assert_eq!(calls.len(), 2, "sent again after the yes");
    assert_eq!(calls[0][GATE_FIELD]["hosts"], json!([]));
    assert_eq!(calls[1][GATE_FIELD]["hosts"], json!(["shop.example.com"]));
    let asks = asked(&wb);
    assert_eq!(asks.len(), 1);
    assert!(
        asks[0].0.contains("Let the agent use example.com in the browser?"),
        "{asks:?}"
    );
    assert_eq!(asks[0].1, ["Allow for this session", "Always allow in this project"]);
    // Allowed once: the next call asks again.
    let mut again = std::pin::pin!(browse(&wb, &fake, "browser_read", json!({})));
    assert!(futures::poll!(again.as_mut()).is_pending(), "it asks again");
}

#[tokio::test]
async fn allow_for_this_session_covers_the_sites_other_hosts_until_stop() {
    let (wb, live) = workbench("acceptEdits");
    let fake = Fake::on("about:blank");
    let call = browse(&wb, &fake, "browser_open", json!({"url": "https://shop.example.com/"}));
    let (opened, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::AllowSession, session())]));
    opened.expect("opened");
    let other = browse(&wb, &fake, "browser_open", json!({"url": "https://docs.example.com/a"}))
        .await
        .expect("no second ask for the same site");
    assert_eq!(other["url"], "https://docs.example.com/a");
    assert_eq!(asked(&wb).len(), 1);
    // Stop ends the session's sites.
    wb.end_browser_sites(SESSION);
    let mut after = std::pin::pin!(browse(&wb, &fake, "browser_read", json!({})));
    assert!(futures::poll!(after.as_mut()).is_pending(), "it asks again after Stop");
}

#[tokio::test]
async fn deny_refuses_the_call_and_the_page_is_not_read() {
    let (wb, live) = workbench("default");
    let fake = Fake::on("about:blank");
    let call = browse(&wb, &fake, "browser_open", json!({"url": "https://shop.example.com/"}));
    let (refused, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::Deny, None)]));
    let refused = refused.expect_err("denied");
    assert!(
        refused.contains("did not allow the agent to use example.com"),
        "{refused}"
    );
    assert_eq!(fake.calls().len(), 1, "the browser never opened it");
    assert_eq!(*fake.url.lock().expect("url"), "about:blank");
}

#[tokio::test]
async fn a_tab_that_moved_to_another_site_is_not_read_before_a_yes() {
    let (wb, live) = workbench("default");
    let mut fake = Fake::on("about:blank");
    fake.click_to = Some("https://pay.other.test/checkout".into());
    *fake.control.lock().expect("control") = "Next".into();
    let call = browse(&wb, &fake, "browser_open", json!({"url": "https://shop.example.com/"}));
    let (opened, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::AllowSession, session())]));
    opened.expect("opened");
    // The click moves the tab to other.test: its page is not read, and the person is asked.
    let call = browse(&wb, &fake, "browser_click", json!({"selector": "#next"}));
    let (clicked, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::Deny, None)]));
    let clicked = clicked.expect("the click ran");
    assert!(clicked.get("text").is_none(), "nothing of the new page: {clicked}");
    assert!(
        clicked["note"].as_str().unwrap_or_default().contains("did not allow"),
        "{clicked}"
    );
    assert!(asked(&wb)[1].0.contains("other.test"));
    // The next call on the tab is refused by the browser until the person says yes.
    let call = browse(&wb, &fake, "browser_read", json!({}));
    let (read, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::Deny, None)]));
    assert!(read.is_err());
    let last = fake.calls().pop().expect("a call");
    assert_eq!(
        last[GATE_FIELD]["hosts"],
        json!(["shop.example.com"]),
        "other.test has no yes"
    );
}

#[tokio::test]
async fn always_allow_in_this_project_is_kept_in_the_store_across_a_reopen() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("sessions.db");
    let (wb, live) = workbench_on(Store::open(&path).expect("a store"), "default");
    let fake = Fake::on("about:blank");
    let call = browse(&wb, &fake, "browser_open", json!({"url": "http://localhost:5173/"}));
    let (opened, ()) = tokio::join!(
        call,
        answers(&wb, &live, vec![(Decision::AllowSession, project("localhost"))])
    );
    opened.expect("opened");
    assert!(asked(&wb)[0].0.contains("the websites on this computer"));
    let record = wb.record(SESSION).expect("the session");
    // Stop ends the session's own sites, not the project's.
    wb.end_browser_sites(SESSION);
    assert!(wb.browser_site_allowed(
        "another",
        &record,
        &site::site_of("http://127.0.0.1:3000/").expect("a site")
    ));
    drop(wb);
    let store = Store::open(&path).expect("the store again");
    let key = ProjectKey {
        scope: "scope",
        identity: "",
        project: &record.summary.project_id,
    };
    assert!(
        store
            .browser_site_allowed("another", &key, THIS_COMPUTER)
            .expect("read")
    );
    assert_eq!(store.forget_browser_sites().expect("forgot"), 1);
    assert!(
        !store
            .browser_site_allowed("another", &key, THIS_COMPUTER)
            .expect("read")
    );
}

#[tokio::test]
async fn plan_refuses_a_click_and_asks_before_a_look() {
    let (wb, live) = workbench("plan");
    let fake = Fake::on("https://shop.example.com/");
    let refused = browse(
        &wb,
        &fake,
        "browser_click",
        json!({"selector": "#a", "purchase": false}),
    )
    .await
    .expect_err("refused");
    assert!(refused.starts_with("plan_mode: "), "{refused}");
    assert!(fake.calls().is_empty(), "the browser never heard of it");
    let call = browse(&wb, &fake, "browser_read", json!({}));
    let (read, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::Allow, None)]));
    assert_eq!(read.expect("read")["text"], "the page");
    assert!(asked(&wb)[0].0.starts_with("Let the agent look at example.com"));
}

#[tokio::test]
async fn a_click_that_looks_like_a_purchase_needs_the_agent_to_say() {
    let (wb, _live) = workbench("bypassPermissions");
    let fake = Fake::on("https://shop.example.com/");
    let unsaid = browse(&wb, &fake, "browser_click", json!({"selector": "#buy"}))
        .await
        .expect_err("refused");
    assert_eq!(unsaid, purchase::UNSAID);
    assert_eq!(fake.calls()[0][GATE_FIELD]["purchase"], "unsaid");
    let not = browse(
        &wb,
        &fake,
        "browser_click",
        json!({"selector": "#buy", "purchase": false}),
    )
    .await
    .expect("an explicit no goes on");
    assert_eq!(not["text"], "the page");
    assert!(asked(&wb).is_empty(), "no ask");
}

#[tokio::test]
async fn a_purchase_asks_in_every_mode_and_the_yes_is_not_kept() {
    for mode in ["default", "acceptEdits", "auto", "bypassPermissions"] {
        let (wb, live) = workbench(mode);
        let fake = Fake::on("https://shop.example.com/");
        // The site is allowed for the session first, where the mode asks.
        let buy = json!({"selector": "#buy", "purchase": true, "what": "a mug", "amount": "$12"});
        let site_ask = if site_gate(
            wb.effective_mode(&wb.record(SESSION).expect("record")).expect("mode"),
            "browser_click",
        ) == Gate::Ask
        {
            vec![(Decision::AllowSession, session())]
        } else {
            vec![]
        };
        let mut each = site_ask.clone();
        each.push((Decision::Allow, None));
        let call = browse(&wb, &fake, "browser_click", buy.clone());
        let (bought, ()) = tokio::join!(call, answers(&wb, &live, each));
        assert_eq!(bought.expect("bought")["text"], "the page", "{mode}");
        let asks = asked(&wb);
        let (question, choices) = asks.last().expect("the purchase ask");
        assert_eq!(question, "Buy on example.com: a mug, $12?", "{mode}");
        assert!(choices.is_empty(), "{mode}: Allow and Deny alone");
        let last = fake.calls().pop().expect("a call");
        assert_eq!(last[GATE_FIELD]["purchase"], json!({"confirmed": "Buy now"}));
        // The next purchase asks again; a no refuses it.
        let call = browse(&wb, &fake, "browser_click", buy);
        let (refused, ()) = tokio::join!(call, answers(&wb, &live, vec![(Decision::Deny, None)]));
        assert!(refused.expect_err("denied").contains("Nothing was bought"), "{mode}");
    }
}

#[tokio::test]
async fn a_purchase_whose_control_changed_after_the_yes_is_not_made() {
    let (wb, live) = workbench("bypassPermissions");
    let fake = Fake::on("https://shop.example.com/");
    let call = browse(
        &wb,
        &fake,
        "browser_click",
        json!({"selector": "#buy", "purchase": true}),
    );
    let changed = async {
        answers(&wb, &live, vec![(Decision::Allow, None)]).await;
        *fake.control.lock().expect("control") = "Buy 10 now".into();
    };
    let (bought, ()) = tokio::join!(call, changed);
    assert!(bought.expect_err("refused").contains("nothing was bought"));
    assert_eq!(asked(&wb)[0].0, "Buy on example.com?");
}

#[test]
fn a_purchase_question_leaves_out_what_the_agent_did_not_say() {
    let site = site::site_of("https://www.example.com/").expect("a site");
    assert_eq!(purchase_question(&site, None, Some("$5")), "Buy on example.com: $5?");
    assert_eq!(
        purchase_question(&site, Some("a mug"), None),
        "Buy on example.com: a mug?"
    );
}
