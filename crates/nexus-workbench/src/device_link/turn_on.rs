//! "Your phone wants to use this computer": while Remote control is off here, one of the person's phones may ask over
//! the link to turn it on, and the desktop app asks the person (LINK.md 10.10). The ask turns nothing on and runs
//! nothing. Only the person's answer here turns Remote control on, through the same switch as Settings › Devices. A
//! phone still needs its own grant here after that.

use crate::hidden_chars::show_hidden;
use crate::session_sync::control::{ControlAsk, Settings};
use crate::session_sync::{Backend, ContentPolicy};
use crate::{Result, Workbench};

/// What a yes does, as the desktop app's question says it.
pub const TURN_ON_DETAIL: &str = "Turn on Remote control to start and control sessions on this computer from your \
                                  phone. You can turn it off in Settings › Devices.";

impl ControlAsk {
    /// "Pixel 8 wants to use this computer", or "Your phone …" when the directory named none.
    pub fn turn_on_title(&self) -> String {
        format!(
            "{} wants to use this computer",
            show_hidden(self.name.as_deref().unwrap_or("Your phone"))
        )
    }
}

impl Workbench {
    /// Whether this computer keeps the ask path while Remote control is off ([`crate::Config::remote_control_asks`]).
    pub(crate) fn takes_turn_on_asks(&self) -> bool {
        self.inner
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remote_control_asks
    }

    /// Keeps that `device`, a verified holder of `backend`'s account, asked to turn Remote control on here. True when
    /// the person sees the question now (`store/turn_on_storage.rs` limits how often).
    pub(crate) fn turn_on_asked(&self, backend: &dyn Backend, device: &str) -> bool {
        match self.store().turn_on_ask(backend.identity(), device, crate::now_ms()) {
            Ok(shown) => shown,
            Err(error) => {
                eprintln!("nexus-workbench: a phone's ask to turn Remote control on was not kept: {error}");
                false
            }
        }
    }

    /// The phones whose ask the person sees now, while Remote control is off and the organization lets it go on.
    pub(crate) fn turn_on_ask_list(&self, backend: &dyn Backend, enabled: bool) -> Vec<ControlAsk> {
        if enabled || self.read_policy(backend) == Some(ContentPolicy::NeverLeaves) {
            return Vec::new();
        }
        // nosemgrep: rust-permissive-default -- display only: an unreadable store shows no question
        let asks = self
            .store()
            .turn_on_asks(backend.identity(), crate::now_ms())
            .unwrap_or_default();
        asks.into_iter()
            .map(|ask| ControlAsk {
                name: backend.device_name(&ask.device_id),
                browser: false,
                device_id: ask.device_id,
                asked_at: ask.shown_at,
            })
            .collect()
    }

    /// Remote control went on here: the asks are answered.
    pub(crate) fn turn_on_answered(&self, backend: &dyn Backend) {
        if let Err(error) = self.store().turn_on_asks_clear(backend.identity()) {
            eprintln!("nexus-workbench: the asks to turn Remote control on stay: {error}");
        }
    }

    /// "Not now" on a phone's ask: it shows nothing for an hour, and the phone no longer hears that Nexus asked.
    pub fn dismiss_turn_on_ask(&self, device: &str) -> Result<Settings> {
        let backend = self
            .inner
            .host
            .session_sync()
            .ok_or("Remote control needs encrypted session sync.")?;
        if !self.sync_current(backend.as_ref()) {
            return Err("Account changed.".into());
        }
        self.store()
            .turn_on_dismiss(backend.identity(), device, crate::now_ms())?;
        self.code_control()
    }
}
