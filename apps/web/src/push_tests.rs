//! Push notifications on this browser: what the switch asks of the browser and of Gateway, in which order, and what it
//! says. The real browser's part has its case in `qa/cases/9-push.mjs`.

use std::cell::RefCell;

use futures::future::{LocalBoxFuture, ready};
use gpui_kit::Modifiers;
use nexus_client_core::http::Bytes;
use nexus_client_core::{Exchange, Method};
use nexus_desktop_settings::change::RowStatus;

use super::*;
use crate::gateway::Caller;
use crate::push::{Browser, Device, Permission, PushHere, State, Subscription};

const KEY: &str = "BKey";

/// A browser and a Gateway, with one log of what each was asked.
struct World {
    log: Vec<String>,
    permission: Permission,
    /// What the person answers when the browser asks.
    answer: Permission,
    held: Option<Subscription>,
    device: Option<Device>,
    made: usize,
    /// Gateway's push key.
    key: Option<&'static str>,
    /// Gateway refuses a registration, or an end of one, with this.
    refuses: Option<(u16, &'static str)>,
    /// Gateway never answers the end of one.
    silent: bool,
}

type Shared = Rc<RefCell<World>>;

fn subscription(name: &str, key: &str) -> Subscription {
    Subscription {
        endpoint: format!("https://push.example/{name}"),
        key: Some(key.into()),
        json: format!("{{\"{name}\"}}"),
    }
}

fn world() -> World {
    World {
        log: Vec::new(),
        permission: Permission::Unasked,
        answer: Permission::Granted,
        held: None,
        device: None,
        made: 0,
        key: Some(KEY),
        refuses: None,
        silent: false,
    }
}

/// Push is on, and Gateway knows this browser as `ndv_old`.
fn on() -> World {
    let held = subscription("old", KEY);
    World {
        permission: Permission::Granted,
        device: Some(Device {
            identity: "someone".into(),
            endpoint: held.endpoint.clone(),
            id: "ndv_old".into(),
        }),
        held: Some(held),
        ..world()
    }
}

struct Fake(Shared);

impl Browser for Fake {
    fn permission(&self) -> Permission {
        self.0.borrow().permission
    }

    fn ask(&self) -> LocalBoxFuture<'static, Permission> {
        let mut world = self.0.borrow_mut();
        world.log.push("ask".into());
        world.permission = world.answer;
        ready(world.answer).boxed_local()
    }

    fn subscription(&self) -> LocalBoxFuture<'_, Result<Option<Subscription>, String>> {
        ready(Ok(self.0.borrow().held.clone())).boxed_local()
    }

    fn subscribe<'a>(&'a self, key: &'a str) -> LocalBoxFuture<'a, Result<Subscription, String>> {
        let mut world = self.0.borrow_mut();
        world.log.push(format!("subscribe {key}"));
        world.made += 1;
        world.held = Some(subscription(&format!("new{}", world.made), key));
        ready(Ok(world.held.clone().expect("held"))).boxed_local()
    }

    fn unsubscribe(&self) -> LocalBoxFuture<'_, Result<(), String>> {
        let mut world = self.0.borrow_mut();
        world.log.push("unsubscribe".into());
        world.held = None;
        ready(Ok(())).boxed_local()
    }

    fn device(&self) -> Option<Device> {
        self.0.borrow().device.clone()
    }

    fn keep_device(&self, device: Option<&Device>) {
        self.0.borrow_mut().device = device.cloned();
    }
}

fn gateway(world: &Shared) -> Caller {
    let world = world.clone();
    Caller::new(move |method, path, _| {
        let mut world = world.borrow_mut();
        let path = path.trim_start_matches("/v1/notifications/").to_string();
        world.log.push(format!("{method} {path}"));
        let refused = |status, code| (status, json!({"error": {"message": "Refused", "code": code}}));
        let (status, body) = match (&method, world.refuses) {
            (&Method::GET, _) => match world.key {
                Some(key) => (200, json!({ "publicKey": key })),
                None => refused(503, "not_configured"),
            },
            (_, Some((status, code))) => refused(status, code),
            (&Method::DELETE, _) if world.silent => return futures::future::pending().boxed_local(),
            _ => (200, json!({ "id": "ndv_1" })),
        };
        let body = Bytes::from(body.to_string());
        ready(Ok(Exchange {
            status,
            headers: Vec::new(),
            body,
        }))
        .boxed_local()
    })
}

/// The app at Settings, on `world`, as after its sign-in.
fn open(app: &Entity<NexusWeb>, world: World, cx: &mut VisualTestContext) -> Shared {
    let shared = Rc::new(RefCell::new(world));
    let browser: Rc<dyn Browser> = Rc::new(Fake(shared.clone()));
    app.update(cx, |app, cx| {
        app.push = PushHere::served_by(gateway(&shared), Some(browser));
        app.sync_push(cx);
    });
    draw(cx);
    shared
}

fn settings(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) {
    app.update(cx, |app, cx| app.open_settings(cx));
    draw(cx);
}

fn press(cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds("settings-push").expect("the switch");
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn state(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<State> {
    app.read_with(cx, |app, _| app.push.state())
}

fn failure(app: &Entity<NexusWeb>, cx: &mut VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, _| app.push.status().and_then(RowStatus::failure))
        .map(|why| why.to_string())
}

fn asked(world: &Shared) -> Vec<String> {
    std::mem::take(&mut world.borrow_mut().log)
}

#[gpui_kit::test]
fn the_switch_turns_push_on_and_off(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let world = open(&app, world(), cx);
    assert!(asked(&world).is_empty(), "where push is off, a page load asks nothing");
    settings(&app, cx);
    assert_eq!(state(&app, cx), Some(State::Off));
    assert_eq!(asked(&world), ["GET push-key"]);

    press(cx);
    assert_eq!(state(&app, cx), Some(State::On));
    assert_eq!(asked(&world), ["ask", "GET push-key", "subscribe BKey", "POST devices"]);
    assert_eq!(world.borrow().device.as_ref().expect("kept").id, "ndv_1");

    press(cx);
    assert_eq!(state(&app, cx), Some(State::Off));
    assert_eq!(asked(&world), ["DELETE devices/ndv_1", "unsubscribe"]);
    assert_eq!(world.borrow().device, None);
    assert_eq!(failure(&app, cx), None);
}

#[gpui_kit::test]
fn a_page_load_registers_again_and_follows_a_new_key(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let world = open(&app, on(), cx);
    assert_eq!(asked(&world), ["GET push-key", "POST devices"]);
    assert_eq!(state(&app, cx), Some(State::On));

    world.borrow_mut().key = Some("BNew");
    app.update(cx, |app, cx| app.sync_push(cx));
    draw(cx);
    assert_eq!(
        asked(&world),
        ["GET push-key", "unsubscribe", "subscribe BNew", "POST devices"]
    );
}

#[gpui_kit::test]
fn a_person_who_says_no_gets_no_subscription(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let no = World {
        answer: Permission::Denied,
        ..world()
    };
    let world = open(&app, no, cx);
    settings(&app, cx);
    asked(&world);
    press(cx);
    assert_eq!(asked(&world), ["ask"]);
    assert_eq!(state(&app, cx), Some(State::Blocked));
    press(cx);
    assert!(asked(&world).is_empty(), "the switch is locked");
}

#[gpui_kit::test]
fn a_refused_registration_leaves_no_subscription_and_says_why(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let full = World {
        refuses: Some((409, "device_limit")),
        ..world()
    };
    let world = open(&app, full, cx);
    settings(&app, cx);
    press(cx);
    assert_eq!(state(&app, cx), Some(State::Off));
    assert_eq!(world.borrow().held, None);
    let why = failure(&app, cx).expect("a reason");
    assert!(why.contains("too many browsers"), "{why}");
}

#[gpui_kit::test]
fn an_end_that_gateway_refuses_still_ends_here(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let world = open(&app, on(), cx);
    settings(&app, cx);
    world.borrow_mut().refuses = Some((500, "internal"));
    press(cx);
    assert_eq!(state(&app, cx), Some(State::Off));
    assert_eq!(world.borrow().held, None);
    assert!(failure(&app, cx).is_some(), "Gateway still has the device");

    // One that Gateway has no more is no failure.
    let world = open(&app, on(), cx);
    world.borrow_mut().refuses = Some((404, "not_found"));
    press(cx);
    assert_eq!(state(&app, cx), Some(State::Off));
    assert_eq!(failure(&app, cx), None);
}

#[gpui_kit::test]
fn a_browser_or_a_gateway_without_push_has_a_locked_switch(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    settings(&app, cx);
    assert!(cx.debug_bounds("settings-push").is_none(), "nobody signed in here");

    let bare = World { key: None, ..world() };
    let world = open(&app, bare, cx);
    app.update(cx, |app, cx| app.read_push(cx));
    draw(cx);
    assert_eq!(state(&app, cx), Some(State::Unavailable));
    asked(&world);
    press(cx);
    assert!(asked(&world).is_empty());

    app.update(cx, |app, cx| {
        app.push = PushHere::served_by(gateway(&world), None);
        app.sync_push(cx);
    });
    draw(cx);
    assert_eq!(state(&app, cx), Some(State::Unsupported));
}

#[gpui_kit::test]
fn a_sign_out_stops_push_and_waits_for_no_slow_gateway(cx: &mut TestAppContext) {
    let (app, _server, _, cx) = signed_in(Some("cs_1"), cx);
    let world = open(&app, on(), cx);
    asked(&world);
    app.update(cx, |app, cx| app.stop_push(cx)).detach();
    draw(cx);
    assert_eq!(asked(&world), ["DELETE devices/ndv_1?reason=signed_out", "unsubscribe"]);

    let world = open(&app, on(), cx);
    asked(&world);
    world.borrow_mut().silent = true;
    let ended = Rc::new(RefCell::new(false));
    let told = ended.clone();
    app.update(cx, |app, cx| {
        let stopped = app.stop_push(cx);
        cx.spawn(async move |_, _| {
            stopped.await;
            *told.borrow_mut() = true;
        })
        .detach();
    });
    cx.executor().advance_clock(Duration::from_secs(3));
    draw(cx);
    assert!(*ended.borrow(), "the sign-out goes on");
    let world = world.borrow();
    assert!(
        world.held.is_none() && world.device.is_none(),
        "this browser shows nothing more"
    );
}
