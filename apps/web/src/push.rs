//! Push notifications on this browser, which it shows also while Nexus is closed. The browser itself keeps the state:
//! on means that the person allowed notifications and that a subscription exists. Gateway sends to the `web` device that
//! carries the subscription.
//!
//! nexus.inc's web app has the same switch on the same origin. Both use its worker (`/push-worker.js`, scope `/app`) and
//! keep the device's id under one key, so each shows and stops what the other one started.
//!
//! The rules are here, over what a browser can do ([`Browser`]); `push_browser.rs` is the real one.

use std::rc::Rc;
use std::time::Duration;

use futures::future::{LocalBoxFuture, select};
use futures::lock::Mutex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client_core::http::call;
use nexus_client_core::{Error, Method, notifications};
use nexus_desktop_settings::change::RowStatus;
use nexus_desktop_settings::kit;
use nexus_desktop_settings::switch_row::{self, SwitchRow};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::app::NexusWeb;
use crate::gateway::Caller;

/// Sign-out waits this long at most for push to stop. A slow Gateway never holds it.
const SIGN_OUT: Duration = Duration::from_secs(3);
/// The part of [`SIGN_OUT`] that Gateway gets, so the browser still has time to unsubscribe.
const REVOKE: Duration = Duration::from_millis(2500);
const TOO_MANY: &str = "You have push on in too many browsers or devices. Turn it off on one, then try again.";

/// What the person answered when the browser asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Nothing yet, or they closed the question.
    Unasked,
    Granted,
    Denied,
}

/// The browser's subscription with its push service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    pub endpoint: String,
    /// Gateway's public key that it was made with, in base64url.
    pub key: Option<String>,
    /// All of it as JSON. Gateway takes it as the device's token.
    pub json: String,
}

/// The device that Gateway answered for a subscription, as nexus.inc's web app keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Whose it is.
    #[serde(default)]
    pub identity: String,
    pub endpoint: String,
    pub id: String,
}

/// What push needs of a browser. An error is a sentence for the person.
pub trait Browser {
    fn permission(&self) -> Permission;
    /// Asks the person. The browser asks only during a click, so call it there, before any wait.
    fn ask(&self) -> LocalBoxFuture<'static, Permission>;
    fn subscription(&self) -> LocalBoxFuture<'_, Result<Option<Subscription>, String>>;
    fn subscribe<'a>(&'a self, key: &'a str) -> LocalBoxFuture<'a, Result<Subscription, String>>;
    fn unsubscribe(&self) -> LocalBoxFuture<'_, Result<(), String>>;
    fn device(&self) -> Option<Device>;
    fn keep_device(&self, device: Option<&Device>);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    /// The person refused, in the browser's settings for the site.
    Blocked,
    /// A browser with no push.
    Unsupported,
    /// Gateway has no push keys.
    Unavailable,
}

impl State {
    fn note(self) -> &'static str {
        match self {
            State::On => "This browser shows what you turned Push on for, even when Nexus is closed.",
            State::Off => "Shows what you turned Push on for, even when Nexus is closed. Your browser asks first.",
            State::Blocked => {
                "Your browser blocks notifications from this site. Allow them in its site settings, then turn this on."
            }
            State::Unsupported => "This browser cannot take push notifications.",
            State::Unavailable => "Push notifications are not set up on this Gateway.",
        }
    }
}

/// A browser with push, and Gateway as the person who is signed in.
#[derive(Clone)]
struct Push {
    browser: Rc<dyn Browser>,
    gateway: Caller,
    identity: String,
}

impl Push {
    /// The state from the browser alone.
    async fn observed(&self) -> Result<State, String> {
        if self.browser.permission() == Permission::Denied {
            return Ok(State::Blocked);
        }
        let on = self.browser.subscription().await?.is_some();
        Ok(if on { State::On } else { State::Off })
    }

    /// Gateway's public key. None: it sends no push.
    async fn key(&self) -> Result<Option<String>, String> {
        match call(&self.gateway, Method::GET, notifications::PUSH_KEY, None).await {
            Ok(answer) => match answer["publicKey"].as_str() {
                Some(key) => Ok(Some(key.to_string())),
                None => Err("Gateway sent no push key.".into()),
            },
            Err(Error::Core(error)) if matches!(error.status, 404 | 503) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    /// The state, with nothing asked of the person.
    async fn read(&self) -> Result<State, String> {
        match self.key().await? {
            Some(_) => self.observed().await,
            None => Ok(State::Unavailable),
        }
    }

    /// Tells Gateway about `current`. Gateway answers the same device for a subscription it knows.
    async fn register(&self, current: &Subscription) -> Result<(), String> {
        let device = json!({ "platform": "web", "token": current.json });
        let answer = match call(&self.gateway, Method::POST, notifications::DEVICES, Some(device)).await {
            Err(Error::Core(error)) if error.code.as_deref() == Some("device_limit") => return Err(TOO_MANY.into()),
            answer => answer.map_err(|error| error.to_string())?,
        };
        let id = answer["id"].as_str().ok_or("Gateway sent no device.")?;
        self.browser.keep_device(Some(&Device {
            identity: self.identity.clone(),
            endpoint: current.endpoint.clone(),
            id: id.to_string(),
        }));
        Ok(())
    }

    /// The subscription for `key`: `held`, or a new one in its place when Gateway's key is another one now.
    async fn subscribed(&self, held: Option<Subscription>, key: &str) -> Result<Subscription, String> {
        let bare = |key: &str| key.trim_end_matches('=').to_string();
        match held {
            Some(held) if held.key.as_deref().map(bare) == Some(bare(key)) => return Ok(held),
            Some(_) => self.browser.unsubscribe().await?,
            None => {}
        }
        self.browser.subscribe(key).await
    }

    /// At sign-in: where push is on here, Gateway hears of the subscription again, as it may be another person's or
    /// organization's now. It never subscribes a browser that had no subscription. Where push is off, no request goes out.
    async fn sync(&self) -> Result<State, String> {
        match self.browser.permission() {
            Permission::Denied => return Ok(State::Blocked),
            Permission::Unasked => return Ok(State::Off),
            Permission::Granted => {}
        }
        let Some(held) = self.browser.subscription().await? else {
            return Ok(State::Off);
        };
        let Some(key) = self.key().await? else {
            return Ok(State::Unavailable);
        };
        let current = self.subscribed(Some(held), &key).await?;
        self.register(&current).await?;
        Ok(State::On)
    }

    /// Turns push on, with the person's answer to the browser's question. A refused registration leaves no subscription.
    async fn turn_on(&self, answer: Permission) -> Result<State, String> {
        match answer {
            Permission::Denied => return Ok(State::Blocked),
            Permission::Unasked => return Ok(State::Off),
            Permission::Granted => {}
        }
        let Some(key) = self.key().await? else {
            return Ok(State::Unavailable);
        };
        let held = self.browser.subscription().await?;
        let current = self.subscribed(held, &key).await?;
        if let Err(error) = self.register(&current).await {
            if let Err(left) = self.browser.unsubscribe().await {
                log::warn!("push: {left}");
            }
            return Err(error);
        }
        Ok(State::On)
    }

    /// Revokes the device kept for `endpoint`. A 404 means that Gateway has it no more.
    async fn revoke(&self, endpoint: &str, signed_out: bool) -> Result<(), String> {
        let Some(device) = self.browser.device().filter(|device| device.endpoint == endpoint) else {
            // The push service tells Gateway that the subscription is gone, at the next push.
            return Ok(());
        };
        let path = notifications::device(&device.id, signed_out);
        match call(&self.gateway, Method::DELETE, &path, None).await {
            Err(Error::Core(error)) if error.status == 404 => Ok(()),
            answer => answer.map(|_| ()).map_err(|error| error.to_string()),
        }
    }

    /// Turns push off. The browser unsubscribes also when Gateway did not take the change, so nothing shows here.
    async fn turn_off(&self) -> Result<State, String> {
        if let Some(held) = self.browser.subscription().await? {
            let revoked = self.revoke(&held.endpoint, false).await;
            self.browser.unsubscribe().await?;
            self.browser.keep_device(None);
            revoked?;
        }
        self.observed().await
    }

    /// Before a sign-out: the next person on this browser does not get this one's notifications. `late` ends the wait
    /// for Gateway.
    async fn sign_out(&self, late: impl Future<Output = ()> + Unpin) -> Result<(), String> {
        if let Some(held) = self.browser.subscription().await? {
            select(Box::pin(self.revoke(&held.endpoint, true)), late).await;
            self.browser.unsubscribe().await?;
        }
        self.browser.keep_device(None);
        Ok(())
    }
}

/// What the window holds for push.
#[derive(Default)]
pub struct PushHere {
    /// The way to Gateway. None: nobody signed in here, so there is no switch.
    gateway: Option<Caller>,
    browser: Option<Rc<dyn Browser>>,
    /// None until the browser and Gateway answered.
    state: Option<State>,
    /// The changes and reads on their way. They run one at a time, so a read never undoes a change.
    running: usize,
    turn: Rc<Mutex<()>>,
    status: Option<RowStatus>,
}

impl PushHere {
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn served_by(gateway: Caller, browser: Option<Rc<dyn Browser>>) -> PushHere {
        PushHere {
            gateway: Some(gateway),
            browser,
            ..PushHere::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> Option<State> {
        self.state
    }

    #[cfg(test)]
    pub(crate) fn status(&self) -> Option<&RowStatus> {
        self.status.as_ref()
    }
}

impl NexusWeb {
    fn push(&self) -> Option<Push> {
        Some(Push {
            browser: self.push.browser.clone()?,
            gateway: self.push.gateway.clone()?,
            identity: self.org().unwrap_or_default().to_string(),
        })
    }

    /// Runs `work` after what came before it, and shows the state that it leaves. `asked`: the person asked for it, so
    /// they hear why it failed.
    fn run_push<F>(&mut self, asked: bool, cx: &mut Context<Self>, work: impl FnOnce(Push) -> F + 'static)
    where
        F: Future<Output = Result<State, String>> + 'static,
    {
        if self.push.browser.is_none() {
            self.push.state = Some(State::Unsupported);
        }
        let Some(push) = self.push() else { return };
        self.push.running += 1;
        self.push.status = asked.then_some(RowStatus::Saving);
        cx.notify();
        let turn = self.push.turn.clone();
        cx.spawn(async move |this, cx| {
            let _turn = turn.lock().await;
            let (state, failure) = match work(push.clone()).await {
                Ok(state) => (state, None),
                // What holds after a change that went through in part.
                Err(error) => (push.observed().await.unwrap_or(State::Off), Some(error)),
            };
            this.update(cx, |this, cx| {
                this.push.running -= 1;
                this.push.state = Some(state);
                match failure {
                    Some(error) if asked => {
                        this.push.status = Some(RowStatus::Failed(format!("{} {error}", tr("Not changed.")).into()));
                    }
                    failure => {
                        if let Some(error) = failure {
                            log::warn!("push: {error}");
                        }
                        if asked {
                            this.push.status = None;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Tells Gateway at sign-in that push is on here, where it is.
    pub(crate) fn sync_push(&mut self, cx: &mut Context<Self>) {
        self.run_push(false, cx, |push| async move { push.sync().await });
    }

    /// Reads the state for the switch.
    pub(crate) fn read_push(&mut self, cx: &mut Context<Self>) {
        self.run_push(false, cx, |push| async move { push.read().await });
    }

    /// Turns push on or off. Call it inside the click: the browser asks the person only then.
    fn change_push(&mut self, on: bool, cx: &mut Context<Self>) {
        if !on {
            return self.run_push(true, cx, |push| async move { push.turn_off().await });
        }
        let Some(browser) = &self.push.browser else { return };
        let answer = browser.ask();
        self.run_push(true, cx, |push| async move { push.turn_on(answer.await).await });
    }

    /// Stops push here before a sign-out. It ends within [`SIGN_OUT`].
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(crate) fn stop_push(&self, cx: &mut Context<Self>) -> Task<()> {
        let Some(push) = self.push() else {
            return Task::ready(());
        };
        let turn = self.push.turn.clone();
        cx.spawn(async move |_, cx| {
            let late = cx.background_executor().timer(SIGN_OUT);
            let revoke = cx.background_executor().timer(REVOKE);
            let stop = async {
                let _turn = turn.lock().await;
                if let Err(error) = push.sign_out(revoke).await {
                    log::warn!("push: {error}");
                }
            };
            select(Box::pin(stop), late).await;
        })
    }

    /// The switch, with its heading. None: nobody is signed in.
    pub(crate) fn render_push(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        self.push.gateway.as_ref()?;
        let state = self.push.state;
        let row = SwitchRow {
            id: "settings-push",
            title: tr("Push notifications on this browser"),
            detail: tr(state.unwrap_or(State::Off).note()),
            on: state == Some(State::On),
            locked: self.push.running > 0 || !matches!(state, Some(State::On | State::Off)),
            status: self.push.status.as_ref(),
        };
        let row = switch_row::render(
            row,
            palette,
            cx.listener(|this, on: &bool, _, cx| this.change_push(*on, cx)),
        );
        Some(
            div()
                .child(kit::group_head(tr("Notifications"), palette).mb(px(0.)))
                .child(row),
        )
    }
}
