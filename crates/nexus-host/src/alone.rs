//! What the app's own service ([`crate::local`]) answers itself while no app is connected: the pull request tools
//! ([`crate::pull_watch`]), and the browser's tools on a headless Chromium of its own ([`crate::cloud_browser`]).
//!
//! A connected app answers both ([`crate::app_relay`]): it watches the pull requests, and its browser is one the
//! person sees. So the service asks [`crate::server::Hub::app_here`] at each call.
//!
//! The headless browser starts with an empty profile, which goes with it. It holds none of the person's cookies, and
//! it types no password and clicks nothing on a page that takes payment details, as on a cloud machine.

use std::sync::Arc;
use std::time::Duration;

use nexus_workbench::mcp_servers::PULL_REQUEST_TOOLS;
use serde_json::Value;

use crate::cloud_browser::Browsers;
use crate::pull_watch::PullRequests;

#[derive(Clone)]
pub(crate) struct Alone {
    /// None: the service has no settings to watch by.
    pulls: Option<Arc<PullRequests>>,
    browsers: Arc<Browsers>,
}

impl Alone {
    pub fn new(pulls: Option<Arc<PullRequests>>, browsers: Arc<Browsers>) -> Alone {
        Alone { pulls, browsers }
    }

    /// The answer to a granted call of session `thread`'s agent, or None for one that needs an app. Waits, so never
    /// on the runtime.
    pub fn answer(&self, thread: &str, input: &Value) -> Option<Value> {
        let message = &input["message"];
        match input["tools"].as_str() {
            Some(PULL_REQUEST_TOOLS) => self.pulls.as_ref()?.answer(thread, message),
            None if input["tools"].is_null() => Some(self.browsers.answer(thread, message)),
            _ => None,
        }
    }

    /// The service stops: its browsers close.
    pub async fn close(&self) {
        self.browsers.close_idle(Duration::ZERO).await;
    }
}

#[cfg(test)]
#[path = "alone_tests.rs"]
mod tests;
