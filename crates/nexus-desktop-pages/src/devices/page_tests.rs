//! The open page registers this computer with no click, once, when Gateway vouches for the person's devices. Otherwise
//! it registers nothing.

#[path = "../budgets_test_support.rs"]
#[allow(dead_code)] // The shared fixture has fields this page does not read.
mod support;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::{DevicesPage, Key, Load, Verb};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use nexus_client::e2e::{self, DeviceKey};
use serde_json::{Value, json};
use support::backend::{BackendFixture, Pending};

struct Page<'a> {
    page: Entity<DevicesPage>,
    cx: &'a mut VisualTestContext,
    gateway: Arc<BackendFixture>,
    key: (String, String),
    /// Held for the whole test: the page and the tests open the app's one key store file, which does not take two
    /// openers at once.
    _store: MutexGuard<'static, ()>,
}

static STORE: Mutex<()> = Mutex::new(());

/// The Devices page with this computer's key read and the directory not read yet.
fn open(cx: &mut TestAppContext) -> Page<'_> {
    let store = STORE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    support::init(cx);
    // The key store work runs on its own thread (`off_thread`), outside the test scheduler.
    cx.executor().allow_parking();
    let gateway = BackendFixture::new();
    let key = DeviceKey::generate();
    let keys = (e2e::b64u(&key.encryption_key()), e2e::b64u(&key.signing_key()));
    let fixture = gateway.clone();
    let (page, cx) = cx.add_window_view(move |window, _| {
        let mut page = DevicesPage::new(support::ctx(window, fixture));
        page.key = Load::Ready(Key::new(key));
        page
    });
    page.update(cx, |page, cx| page.load(cx));
    cx.run_until_parked();
    Page {
        page,
        cx,
        gateway,
        key: keys,
        _store: store,
    }
}

fn take(gateway: &BackendFixture, post: bool) -> Option<Pending> {
    let mut pending = gateway.pending.lock().unwrap();
    let index = pending
        .iter()
        .position(|request| request.path == "/v1/devices" && matches!(request.verb, Verb::Post) == post)?;
    Some(pending.remove(index))
}

fn wait(page: &Entity<DevicesPage>, cx: &mut VisualTestContext, done: impl Fn(&DevicesPage) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if page.read_with(cx, |page, _| done(page)) {
            return;
        }
        assert!(Instant::now() < deadline, "the key store did not answer");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn me(key: &(String, String), state: &str) -> Value {
    json!({ "id": "dev_me", "name": "Studio Mac", "encryptionKey": key.0, "signingKey": key.1, "state": state,
        "approvedBy": null, "approvalSignature": null, "createdAt": "2026-11-26T10:00:00Z",
        "approvedAt": "2026-11-26T10:00:00Z", "revokedAt": null })
}

fn phone() -> Value {
    let key = DeviceKey::generate();
    json!({ "id": "dev_phone", "name": "iPhone", "encryptionKey": e2e::b64u(&key.encryption_key()),
        "signingKey": e2e::b64u(&key.signing_key()), "state": "trusted", "approvedBy": null,
        "approvalSignature": null, "createdAt": "2026-11-20T10:00:00Z", "approvedAt": "2026-11-20T10:00:00Z",
        "revokedAt": null })
}

#[gpui_kit::test]
fn gateway_mode_registers_this_computer_with_no_click_once(cx: &mut TestAppContext) {
    let Page {
        page,
        cx,
        gateway,
        key,
        _store,
    } = open(cx);
    let directory = take(&gateway, false).expect("the page reads the directory");
    support::answer(directory, json!({ "trust": "gateway", "devices": [phone()] }), cx);

    let registration = take(&gateway, true).expect("the page registers this computer itself");
    let body = registration.body.clone().expect("a body");
    assert_eq!(
        (body["encryptionKey"].as_str(), body["signingKey"].as_str()),
        (Some(&*key.0), Some(&*key.1))
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    support::answer(registration, me(&key, "trusted"), cx);

    let reread = take(&gateway, false).expect("the page reads the list again");
    support::answer(
        reread,
        json!({ "trust": "gateway", "devices": [phone(), me(&key, "trusted")] }),
        cx,
    );
    assert!(
        take(&gateway, true).is_none(),
        "a listed computer registers nothing more"
    );
    page.update(cx, |page, _| {
        assert!(page.me().is_some(), "this computer is listed");
        assert!(page.outcome.is_none(), "{:?}", page.outcome);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    refuse_the_rest(&gateway, cx);
}

#[gpui_kit::test]
fn a_refused_registration_is_not_sent_again_by_itself(cx: &mut TestAppContext) {
    let Page {
        page,
        cx,
        gateway,
        _store,
        ..
    } = open(cx);
    let empty = || json!({ "trust": "gateway", "devices": [] });
    support::answer(take(&gateway, false).expect("the directory"), empty(), cx);
    let registration = take(&gateway, true).expect("a registration");
    registration
        .answer
        .send(Err(nexus_client::error::Transport::Other("refused".into()).into()))
        .unwrap();
    cx.run_until_parked();
    support::answer(take(&gateway, false).expect("the list again"), empty(), cx);
    assert!(take(&gateway, true).is_none(), "the person presses Try again");
    page.update(cx, |page, _| {
        assert!(page.outcome.as_ref().is_some_and(|(_, _, error)| *error))
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    refuse_the_rest(&gateway, cx);
}

/// In approvals mode, or with no mode named, the page registers nothing by itself.
#[gpui_kit::test]
fn a_gateway_that_does_not_vouch_registers_nothing(cx: &mut TestAppContext) {
    for directory in [
        json!({ "devices": [phone()] }),
        json!({ "trust": "approvals", "devices": [phone()] }),
    ] {
        let Page {
            cx, gateway, _store, ..
        } = open(cx);
        support::answer(take(&gateway, false).expect("the directory"), directory, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(take(&gateway, true).is_none());
        refuse_the_rest(&gateway, cx);
    }
}

#[gpui_kit::test]
fn a_revoked_computer_registers_again_under_its_name_with_a_new_key(cx: &mut TestAppContext) {
    let Page {
        page,
        cx,
        gateway,
        key,
        _store,
    } = open(cx);
    support::answer(
        take(&gateway, false).expect("the directory"),
        json!({ "trust": "gateway", "devices": [me(&key, "revoked")] }),
        cx,
    );
    assert!(
        take(&gateway, true).is_none(),
        "a revoked computer waits for the person"
    );
    page.update(cx, |page, cx| page.new_key(cx));
    wait(
        &page,
        cx,
        |page| matches!(&page.key, Load::Ready(new) if new.encryption_key != key.0),
    );
    let registration = take(&gateway, true).expect("the new key registers");
    let body = registration.body.clone().expect("a body");
    assert_eq!(body["name"], "Studio Mac");
    assert_ne!(body["encryptionKey"].as_str(), Some(&*key.0));
    gateway.pending.lock().unwrap().push(registration);
    refuse_the_rest(&gateway, cx);
}

/// Every request still open gets a refusal, so no page task waits on a dropped answer when the test ends.
fn refuse_the_rest(gateway: &BackendFixture, cx: &mut VisualTestContext) {
    loop {
        let open: Vec<_> = gateway.pending.lock().unwrap().drain(..).collect();
        if open.is_empty() {
            return;
        }
        for request in open {
            request
                .answer
                .send(Err(nexus_client::error::Transport::Other("test ended".into()).into()))
                .ok();
        }
        cx.run_until_parked();
    }
}
