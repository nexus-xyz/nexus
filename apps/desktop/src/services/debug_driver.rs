//! `NEXUS_DEBUG_DRIVER=<port>`, debug builds only: a QA runner drives the app by name, not by pixel, the same on
//! Linux, macOS and Windows. It is the shape of WebDriver and Playwright: a local socket, a command per line, the
//! app's accessibility tree to find things by role and label, and the app's own actions to act on them.
//!
//! The socket is loopback TCP on 127.0.0.1: the one local socket std has on all three systems (std has no named
//! pipes, and no Unix sockets on Windows). Port 0 takes a free port; the log line says which. Any local process can
//! connect, so this module is compiled out of release builds (`services/mod.rs`), and unset it opens nothing.
//!
//! One JSON object per line in, one per line out:
//!
//! - `{"cmd":"tree"}`: `{"ok":true,"tree":{...}}`, the front window's AccessKit tree (`Window::debug_a11y_tree_json`).
//!   The first call turns the tree on (`Window::force_a11y_active`) and waits for the frame that builds it.
//! - `{"cmd":"actions"}`: `{"ok":true,"actions":["workspace::NewChat",...]}`, every registered action's name.
//! - `{"cmd":"action","name":"workspace::ToggleSidebar"}`, with an optional `"data"` object for an action that takes
//!   fields: dispatched to the front window's focused element, as its key would be. `available` says whether a
//!   handler on that path, or a global one, takes it.
//!
//! Anything else answers `{"ok":false,"error":{"code":"...","message":"..."}}`: `bad_request`, `unknown_command`,
//! `unknown_action`, `bad_action`, `no_window` or `no_tree`.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use gpui_kit::{AnyWindowHandle, App, AsyncApp};
use serde_json::{Value, json};

/// A line, and where its answer goes.
type Request = (String, oneshot::Sender<String>);

#[derive(Debug, PartialEq)]
enum Command {
    Tree,
    Actions,
    Action { name: String, data: Option<Value> },
}

/// Opens the socket when `NEXUS_DEBUG_DRIVER` names a port. Unset, it does nothing.
pub fn start(cx: &mut App) {
    let Some(value) = crate::services::config::debug_driver_port() else {
        return;
    };
    let Ok(port) = value.trim().parse::<u16>() else {
        log::warn!("debug driver: {value:?} is not a port: the driver is off");
        return;
    };
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(listener) => listener,
        Err(error) => {
            log::warn!("debug driver: 127.0.0.1:{port}: {error}: the debug driver is off");
            return;
        }
    };
    if let Ok(address) = listener.local_addr() {
        log::info!("debug driver listening on {address}");
    }
    let (requests, mut incoming) = mpsc::unbounded::<Request>();
    let accept = std::thread::Builder::new().name("debug-driver".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let requests = requests.clone();
            std::thread::spawn(move || serve(stream, requests));
        }
    });
    if let Err(error) = accept {
        log::warn!("debug driver: {error}: the debug driver is off");
        return;
    }
    // Commands run on the UI thread, one at a time, in the order they came.
    cx.spawn(async move |cx| {
        while let Some((line, reply)) = incoming.next().await {
            let _ = reply.send(answer(&line, cx).await.to_string());
        }
    })
    .detach();
}

/// One connection: each line it sends gets one line back. It ends when the peer closes.
fn serve(stream: TcpStream, requests: mpsc::UnboundedSender<Request>) {
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        let (reply, answer) = oneshot::channel();
        if requests.unbounded_send((line, reply)).is_err() {
            return;
        }
        let Ok(text) = futures::executor::block_on(answer) else {
            return;
        };
        if writeln!(out, "{text}").is_err() {
            return;
        }
    }
}

fn failure(code: &str, message: impl std::fmt::Display) -> Value {
    json!({"ok": false, "error": {"code": code, "message": message.to_string()}})
}

fn parse(line: &str) -> Result<Command, Value> {
    let request: Value = serde_json::from_str(line).map_err(|error| failure("bad_request", error))?;
    let Some(cmd) = request.get("cmd").and_then(Value::as_str) else {
        return Err(failure("bad_request", "expected an object with a string \"cmd\""));
    };
    match cmd {
        "tree" => Ok(Command::Tree),
        "actions" => Ok(Command::Actions),
        "action" => {
            let Some(name) = request.get("name").and_then(Value::as_str) else {
                return Err(failure("bad_request", "\"action\" needs a string \"name\""));
            };
            let data = request.get("data").cloned();
            Ok(Command::Action {
                name: name.to_string(),
                data,
            })
        }
        other => Err(failure("unknown_command", format!("no command {other:?}"))),
    }
}

async fn answer(line: &str, cx: &mut AsyncApp) -> Value {
    match parse(line) {
        Err(error) => error,
        Ok(Command::Actions) => cx.update(|cx| json!({"ok": true, "actions": cx.all_action_names()})),
        Ok(Command::Action { name, data }) => cx.update(|cx| dispatch(&name, data, cx)),
        Ok(Command::Tree) => {
            // ponytail: polls for up to 2 s; the frame the tree turns on normally draws within one.
            for _ in 0..40 {
                match cx.update(read_tree) {
                    Ok(Some(tree)) => return json!({"ok": true, "tree": tree}),
                    Ok(None) => cx.background_executor().timer(Duration::from_millis(50)).await,
                    Err(error) => return error,
                }
            }
            failure("no_tree", "the window drew no accessibility tree within 2 s")
        }
    }
}

/// The focused window, else the first one: with no window manager (a virtual display) none is focused.
fn front_window(cx: &App) -> Option<AnyWindowHandle> {
    cx.active_window().or_else(|| cx.windows().into_iter().next())
}

/// The front window's last tree, after turning the tree on. `Ok(None)` until a frame has built one.
fn read_tree(cx: &mut App) -> Result<Option<Value>, Value> {
    let Some(window) = front_window(cx) else {
        return Err(failure("no_window", "the app has no window"));
    };
    let text = window
        .update(cx, |_, window, _| {
            window.force_a11y_active();
            window.debug_a11y_tree_json()
        })
        .map_err(|error| failure("no_window", error))?;
    text.map(|text| serde_json::from_str(&text).map_err(|error| failure("no_tree", error)))
        .transpose()
}

fn dispatch(name: &str, data: Option<Value>, cx: &mut App) -> Value {
    if !cx.all_action_names().iter().any(|known| *known == name) {
        return failure(
            "unknown_action",
            format!("no action {name:?}; {{\"cmd\":\"actions\"}} lists them"),
        );
    }
    let action = match cx.build_action(name, data) {
        Ok(action) => action,
        Err(error) => return failure("bad_action", format!("{error:#}")),
    };
    let Some(window) = front_window(cx) else {
        return failure("no_window", "the app has no window");
    };
    let dispatched = window.update(cx, |_, window, cx| {
        let available = window.available_actions(cx).iter().any(|other| other.name() == name);
        window.dispatch_action(action, cx);
        available
    });
    match dispatched {
        Ok(available) => json!({"ok": true, "available": available}),
        Err(error) => failure("no_window", error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, VisualContext as _, actions};
    use std::cell::Cell;
    use std::rc::Rc;

    actions!(debug_driver_test, [Ping]);

    fn code(answer: &Value) -> &str {
        answer["error"]["code"].as_str().unwrap_or("")
    }

    #[test]
    fn parses_each_command() {
        assert_eq!(parse(r#"{"cmd":"tree"}"#), Ok(Command::Tree));
        assert_eq!(parse(r#"{"cmd":"actions"}"#), Ok(Command::Actions));
        assert_eq!(
            parse(r#"{"cmd":"action","name":"workspace::NewChat"}"#),
            Ok(Command::Action {
                name: "workspace::NewChat".into(),
                data: None
            })
        );
        assert_eq!(
            parse(r#"{"cmd":"action","name":"a::B","data":{"x":1}}"#),
            Ok(Command::Action {
                name: "a::B".into(),
                data: Some(json!({"x": 1}))
            })
        );
    }

    #[test]
    fn a_bad_line_is_an_error_answer_not_a_panic() {
        for (line, expected) in [
            ("not json", "bad_request"),
            ("", "bad_request"),
            ("[]", "bad_request"),
            (r#"{"cmd":1}"#, "bad_request"),
            (r#"{"cmd":"action"}"#, "bad_request"),
            (r#"{"cmd":"action","name":7}"#, "bad_request"),
            (r#"{"cmd":"click"}"#, "unknown_command"),
        ] {
            let error = parse(line).unwrap_err();
            assert_eq!(error["ok"], json!(false), "{line}");
            assert_eq!(code(&error), expected, "{line}");
        }
    }

    #[gpui_kit::test]
    fn dispatches_a_registered_action_by_name(cx: &mut TestAppContext) {
        let pings = Rc::new(Cell::new(0));
        let seen = pings.clone();
        cx.update(|cx| {
            cx.on_action(move |_: &Ping, _| seen.set(seen.get() + 1));
        });
        cx.add_empty_window();
        let answer = cx.update(|cx| dispatch("debug_driver_test::Ping", None, cx));
        assert_eq!(answer, json!({"ok": true, "available": true}));
        assert_eq!(pings.get(), 1);
    }

    #[gpui_kit::test]
    fn an_unknown_action_is_an_error(cx: &mut TestAppContext) {
        cx.add_empty_window();
        let answer = cx.update(|cx| dispatch("nope::Nothing", None, cx));
        assert_eq!(code(&answer), "unknown_action");
    }

    #[gpui_kit::test]
    fn no_window_is_an_error(cx: &mut TestAppContext) {
        let answer = cx.update(|cx| dispatch("debug_driver_test::Ping", None, cx));
        assert_eq!(code(&answer), "no_window");
        assert_eq!(code(&cx.update(read_tree).unwrap_err()), "no_window");
    }

    #[gpui_kit::test]
    fn the_tree_turns_on_and_comes_back_after_a_frame(cx: &mut TestAppContext) {
        let window = cx.add_empty_window().window_handle();
        // The first read turns the tree on; no frame has built one yet.
        assert_eq!(cx.update(read_tree), Ok(None));
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
        let tree = cx.update(read_tree).unwrap().expect("a tree after a frame");
        assert!(
            tree["nodes"].as_object().is_some_and(|nodes| !nodes.is_empty()),
            "{tree}"
        );
    }
}
