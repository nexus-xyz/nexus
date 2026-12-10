//! An agent's window commands (`nexus_workbench::app_actions::window`), as the agent's browser calls reach the windows
//! (`side/browser/agent.rs`): the store's owner checks the call, then hands it here through [`run`], on its own
//! thread; the GPUI thread runs it on one window's workspace (`workspace/dispatch.rs`) and answers.
//!
//! - In the app, the runner's host calls [`run`] (`code_run.rs`, `GpuiHost::window`).
//! - In the background service, the service pushes the command to the app (`WINDOW_EVENT`), and the app's service
//!   connection calls [`run`] (`code_run.rs`, `ServiceSink`).
//!
//! The command goes to the window that shows the calling session, else to the window focused last
//! ([`super::agent_target`]). With no window open, none opens: the answer is `ui_unavailable`.

use std::sync::OnceLock;
use std::sync::mpsc;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use nexus_workbench::app_actions::{WindowCall, window};
use nexus_workbench::linked::OrchError;
use serde_json::Value;

type Answer = Result<Value, OrchError>;

struct Ask {
    call: WindowCall,
    reply: mpsc::Sender<Answer>,
}

static ASKS: OnceLock<UnboundedSender<Ask>> = OnceLock::new();

/// Answer agents' window commands on the GPUI thread from now on.
pub(crate) fn install(cx: &mut App) {
    let (send, mut asks) = unbounded::<Ask>();
    if ASKS.set(send).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        use futures::StreamExt;
        while let Some(Ask { call, reply }) = asks.next().await {
            let answer = cx.update(|cx| answer(&call, cx));
            if reply.send(answer).is_err() {
                log::debug!("an agent's window command answered after its caller stopped waiting");
            }
        }
    })
    .detach();
}

/// Runs `call` in a window and waits for its answer, up to `window::WAIT`. Never on the GPUI thread: it waits for it.
pub(crate) fn run(call: WindowCall) -> Answer {
    let (reply, answer) = mpsc::channel();
    let posted = ASKS
        .get()
        .is_some_and(|asks| asks.unbounded_send(Ask { call, reply }).is_ok());
    if !posted {
        return Err(window::unavailable());
    }
    answer
        .recv_timeout(window::WAIT)
        .unwrap_or_else(|_| Err(window::unavailable()))
}

/// The window's answer to `call`, on the GPUI thread.
fn answer(call: &WindowCall, cx: &mut App) -> Answer {
    let Some((handle, workspace)) = super::agent_target(&call.caller, cx) else {
        return Err(window::unavailable());
    };
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.on_window_command(&call.command, window, cx)
            })
        })
        .unwrap_or_else(|_| Err(window::unavailable()))
}
