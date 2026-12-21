//! The Cloud machines tab's picks, and its real Gateway calls against a fake Gateway.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui_kit::{Entity, ScrollHandle, TestAppContext, VisualTestContext, WindowAppearance};
use nexus_client::cloud_keep_awake::{Keep, Settings};
use serde_json::{Value, json};

use super::*;
use core::prelude::v1::test;

fn labels(choices: &[Choice]) -> Vec<&str> {
    choices.iter().map(|choice| choice.label.as_str()).collect()
}

fn current(choices: &[Choice]) -> Vec<&str> {
    choices
        .iter()
        .filter(|choice| choice.current)
        .map(|choice| choice.label.as_str())
        .collect()
}

fn answer() -> Value {
    json!({
        "sleepAfterMinutes": null,
        "answerWaitMinutes": 60,
        "keeps": {},
        "taskHoldMinutes": 240,
        "machineHoldMinutes": 720,
        "defaults": { "sleepAfterMinutes": 10 },
        "limits": { "sleepAfterMaxMinutes": 60, "machineHoldMaxMinutes": 480 }
    })
}

#[test]
fn sleep_after_offers_the_organization_default_and_durations_up_to_the_limit() {
    let settings = Settings::of(&answer());
    let choices = sleep_after_choices(&settings);
    assert_eq!(
        labels(&choices),
        ["Organization default (10 min)", "5 min", "15 min", "30 min", "1 hour"]
    );
    assert_eq!(current(&choices), ["Organization default (10 min)"]);
    // A value set elsewhere, past today's limit, still shows as picked.
    let mut settings = settings;
    settings.values.sleep_after_minutes = Some(120);
    assert_eq!(current(&sleep_after_choices(&settings)), ["2 hours"]);
}

#[test]
fn holds_stop_at_the_longest_run_and_answer_wait_can_be_off() {
    let settings = Settings::of(&answer());
    assert_eq!(
        labels(&machine_hold_choices(&settings)),
        ["1 hour", "2 hours", "4 hours", "8 hours", "12 hours"],
        "the machine's own 12 h stays, though over the 8 h limit"
    );
    assert_eq!(labels(&task_hold_choices(&settings)).last(), Some(&"24 hours"));
    assert_eq!(labels(&answer_wait_choices(&settings))[0], "Off");
}

/// A fake Gateway: an answer per `METHOD path`, and the bodies it was sent.
<<<<<<< HEAD
pub(crate) struct Server {
=======
struct Server {
>>>>>>> origin/main
    runtime: tokio::runtime::Runtime,
    url: String,
    answers: Arc<Mutex<HashMap<String, (u16, Value)>>>,
    seen: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Server {
<<<<<<< HEAD
    pub(crate) fn new(answers: &[(&str, u16, Value)]) -> Server {
=======
    fn new(answers: &[(&str, u16, Value)]) -> Server {
>>>>>>> origin/main
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let answers = Arc::new(Mutex::new(
            answers
                .iter()
                .map(|(route, status, body)| (route.to_string(), (*status, body.clone())))
                .collect::<HashMap<_, _>>(),
        ));
        let seen = Arc::new(Mutex::new(Vec::new()));
        std::thread::spawn({
            let (answers, seen) = (answers.clone(), seen.clone());
            move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let (route, body) = read(&mut stream);
                    seen.lock().unwrap().push((route.clone(), body));
                    let (status, body) = answers
                        .lock()
                        .unwrap()
                        .get(&route)
                        .cloned()
                        .unwrap_or((404, json!({ "error": { "code": "not_found", "message": "no route" } })));
                    let body = body.to_string();
                    let reply = format!(
                        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(reply.as_bytes());
                }
            }
        });
        Server {
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
            url,
            answers,
            seen,
        }
    }

<<<<<<< HEAD
    pub(crate) fn answer(&self, route: &str, status: u16, body: Value) {
        self.answers.lock().unwrap().insert(route.into(), (status, body));
    }

    pub(crate) fn sent(&self, route: &str) -> Vec<Value> {
=======
    fn answer(&self, route: &str, status: u16, body: Value) {
        self.answers.lock().unwrap().insert(route.into(), (status, body));
    }

    fn sent(&self, route: &str) -> Vec<Value> {
>>>>>>> origin/main
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .filter(|(r, _)| r == route)
            .map(|(_, body)| body.clone())
            .collect()
    }
}

/// One request's `METHOD path` and JSON body (null when none).
fn read(stream: &mut std::net::TcpStream) -> (String, Value) {
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let mut data = Vec::new();
    let mut buffer = [0; 4096];
    let head_end = loop {
        if let Some(at) = data.windows(4).position(|part| part == b"\r\n\r\n") {
            break at + 4;
        }
        let count = stream.read(&mut buffer).unwrap_or(0);
        if count == 0 {
            return (String::new(), Value::Null);
        }
        data.extend_from_slice(&buffer[..count]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).to_string();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while data.len() < head_end + length {
        let count = stream.read(&mut buffer).unwrap_or(0);
        if count == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..count]);
    }
    let mut words = head.split_whitespace();
    let route = format!("{} {}", words.next().unwrap_or(""), words.next().unwrap_or(""));
    let body = serde_json::from_slice(&data[head_end..]).unwrap_or(Value::Null);
    (route, body)
}

<<<<<<< HEAD
pub(crate) fn open<'a>(
    cx: &'a mut TestAppContext,
    server: &Server,
) -> (Entity<CloudKeepAwake>, &'a mut VisualTestContext) {
=======
fn open<'a>(cx: &'a mut TestAppContext, server: &Server) -> (Entity<CloudKeepAwake>, &'a mut VisualTestContext) {
>>>>>>> origin/main
    cx.update(gpui_kit::init);
    let gateway = crate::gateway::Gateway::for_view_test(server.runtime.handle().clone())
        .switched(&server.url)
        .0;
    let backend = Arc::new(gateway);
    cx.add_window_view(|window, cx| {
        let ctx = Ctx {
            device: crate::DeviceCtx {
                local_workspace: false,
                settings_fields: crate::settings_fields::SettingsFields::new(window, ScrollHandle::new()),
                gateway_url: "http://gateway.invalid".into(),
                navigate: Rc::new(|_, _, _| {}),
                navigate_settings: Rc::new(|_, _, _| {}),
                switch_gateway: Rc::new(|_, _, _| Ok(())),
                settings_saved: Rc::new(|_, _| {}),
                restart_for_update: Rc::new(|_| Ok(())),
                restart_for_service: Rc::new(|_| Ok(())),
                code: Rc::new(|_| crate::CodeAccess::default()),
                new_code_session: Rc::new(|_, _| {}),
                device_fixer: None,
            },
            gateway: crate::gateway::account::AccountGateway::fixture(backend),
            org: "fixture".into(),
            org_name: "Fixture".into(),
            email: "fixture@example.test".into(),
            identity: None,
            new_cloud_session: Rc::new(|_, _| {}),
            codex_team_api: Rc::new(|_, _| {}),
            team: Rc::new(|_| Default::default()),
            watch: Rc::new(|_, _, _| {}),
            fixer: crate::setup::Fixer::inert(),
        };
        cx.set_global(crate::Theme(crate::palette::Palette::for_choice(
            crate::palette::ThemeChoice::System,
            WindowAppearance::Light,
        )));
        CloudKeepAwake::new(ctx, cx)
    })
}

<<<<<<< HEAD
pub(crate) fn wait_for(
=======
fn wait_for(
>>>>>>> origin/main
    server: &Server,
    tab: &Entity<CloudKeepAwake>,
    cx: &mut VisualTestContext,
    done: impl Fn(&CloudKeepAwake) -> bool,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if tab.read_with(cx, |tab, _| done(tab)) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "the tab's call did not settle");
        server.runtime.block_on(async {
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        });
    }
}

#[gpui_kit::test]
fn a_gateway_without_the_route_hides_the_settings(cx: &mut TestAppContext) {
    // The fake answers an unknown route as Gateway does: 404 `not_found`.
    let server = Server::new(&[]);
    let (tab, cx) = open(cx, &server);
    wait_for(&server, &tab, cx, |tab| tab.state != State::Loading);
    tab.read_with(cx, |tab, _| assert_eq!(tab.state, State::NotOffered));
}

#[gpui_kit::test]
fn a_switch_saves_only_its_key_and_a_refusal_puts_it_back(cx: &mut TestAppContext) {
    let server = Server::new(&[("GET /v1/cloud/keep-awake", 200, answer())]);
    let mut saved = answer();
    saved["keeps"] = json!({ "browser": false });
    server.answer("PUT /v1/cloud/keep-awake", 200, saved);
    let (tab, cx) = open(cx, &server);
    wait_for(&server, &tab, cx, |tab| matches!(tab.state, State::Ready(_)));

    tab.update(cx, |tab, cx| tab.save(Change::Keep(Keep::Browser, false), cx));
    wait_for(&server, &tab, cx, |tab| !tab.saving);
    assert_eq!(
        server.sent("PUT /v1/cloud/keep-awake"),
        [json!({ "keeps": { "browser": false } })]
    );
    let browser = |tab: &CloudKeepAwake| match &tab.state {
        State::Ready(settings) => settings.values.keeps.get(Keep::Browser),
        other => panic!("not ready: {other:?}"),
    };
    tab.read_with(cx, |tab, _| assert!(!browser(tab)));

    server.answer(
        "PUT /v1/cloud/keep-awake",
        400,
        json!({ "error": { "code": "invalid_keep_awake", "message": "out of range" } }),
    );
    tab.update(cx, |tab, cx| {
        tab.save(Change::Keep(Keep::Browser, true), cx);
        // Shown at once, before Gateway answers.
        assert!(browser(tab));
    });
    wait_for(&server, &tab, cx, |tab| !tab.saving);
    tab.read_with(cx, |tab, _| {
        assert!(!browser(tab), "the refused change is undone");
        assert_eq!(
            tab.problem.as_deref(),
            Some("Gateway does not take that value now. Pick another.")
        );
    });
}
