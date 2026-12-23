//! This browser as push needs it ([`crate::push::Browser`]): nexus.inc's worker, its subscription, and the device's id
//! in the page's storage. WebAssembly only.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use futures::StreamExt as _;
use futures::channel::mpsc::unbounded;
use futures::future::{FutureExt as _, LocalBoxFuture};
use js_sys::{Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Notification, NotificationPermission, PushSubscription, PushSubscriptionOptionsInit, RegistrationOptions,
    ServiceWorkerContainer, ServiceWorkerRegistration, ServiceWorkerState,
};

use crate::push::{Browser, Device, Permission, Subscription};

/// nexus.inc's push worker, and the pages it is for. The same as in its web app, so a browser holds one subscription.
const WORKER: &str = "/push-worker.js";
const SCOPE: &str = "/app";
/// Where nexus.inc's web app keeps the device's id.
const KEY: &str = "nexus.webPush.device";
const NOT_STARTED: &str = "The push worker did not start. Try again.";

pub struct ThisBrowser(ServiceWorkerContainer);

/// This browser, when it has push. A page that is not served over HTTPS has none.
pub fn this_browser() -> Option<ThisBrowser> {
    let window = web_sys::window()?;
    let has = |on: &JsValue, name: &str| Reflect::get(on, &name.into()).is_ok_and(|part| !part.is_undefined());
    let navigator = window.navigator();
    (has(&window, "PushManager") && has(&window, "Notification") && has(&navigator, "serviceWorker"))
        .then(|| ThisBrowser(navigator.service_worker()))
}

fn words(error: JsValue) -> String {
    match error.dyn_ref::<js_sys::Error>() {
        Some(error) => String::from(error.message()),
        None => error.as_string().unwrap_or_else(|| format!("{error:?}")),
    }
}

async fn done<T: JsCast>(promise: Result<Promise, JsValue>) -> Result<T, String> {
    let value = JsFuture::from(promise.map_err(words)?).await.map_err(words)?;
    Ok(value.unchecked_into())
}

fn permission(answer: NotificationPermission) -> Permission {
    match answer {
        NotificationPermission::Granted => Permission::Granted,
        NotificationPermission::Denied => Permission::Denied,
        _ => Permission::Unasked,
    }
}

fn read(held: &PushSubscription) -> Result<Subscription, String> {
    let key = held.options().application_server_key().ok().flatten();
    let json = js_sys::JSON::stringify(held).map_err(words)?;
    Ok(Subscription {
        endpoint: held.endpoint(),
        key: key.map(|key| BASE64.encode(Uint8Array::new(&key).to_vec())),
        json: json.into(),
    })
}

/// Waits until the worker of `registration` runs. `register` can answer before that, and a subscription then fails.
async fn active(registration: &ServiceWorkerRegistration) -> Result<(), String> {
    if registration.active().is_some() {
        return Ok(());
    }
    let worker = registration.installing().or_else(|| registration.waiting());
    let worker = worker.ok_or(NOT_STARTED)?;
    let (told, mut changes) = unbounded();
    let listener = Closure::<dyn FnMut()>::new(move || _ = told.unbounded_send(()));
    worker.set_onstatechange(Some(listener.as_ref().unchecked_ref::<Function>()));
    let started = loop {
        match worker.state() {
            ServiceWorkerState::Activated => break Ok(()),
            ServiceWorkerState::Redundant => break Err(NOT_STARTED.to_string()),
            _ => _ = changes.next().await,
        }
    };
    worker.set_onstatechange(None);
    started
}

impl ThisBrowser {
    async fn held(&self) -> Result<Option<PushSubscription>, String> {
        let registration: JsValue = done(Ok(self.0.get_registration_with_document_url(SCOPE))).await?;
        if registration.is_undefined() {
            return Ok(None);
        }
        let registration: ServiceWorkerRegistration = registration.unchecked_into();
        let manager = registration.push_manager().map_err(words)?;
        let held: JsValue = done(manager.get_subscription()).await?;
        Ok((!held.is_null()).then(|| held.unchecked_into()))
    }
}

impl Browser for ThisBrowser {
    fn permission(&self) -> Permission {
        permission(Notification::permission())
    }

    fn ask(&self) -> LocalBoxFuture<'static, Permission> {
        let now = self.permission();
        if now != Permission::Unasked {
            return futures::future::ready(now).boxed_local();
        }
        let asked = Notification::request_permission();
        async move {
            match done::<JsValue>(asked).await {
                Ok(answer) => NotificationPermission::from_js_value(&answer).map_or(Permission::Unasked, permission),
                Err(error) => {
                    log::warn!("push: {error}");
                    Permission::Unasked
                }
            }
        }
        .boxed_local()
    }

    fn subscription(&self) -> LocalBoxFuture<'_, Result<Option<Subscription>, String>> {
        async move { self.held().await?.as_ref().map(read).transpose() }.boxed_local()
    }

    fn subscribe<'a>(&'a self, key: &'a str) -> LocalBoxFuture<'a, Result<Subscription, String>> {
        async move {
            let bytes = BASE64
                .decode(key.trim_end_matches('='))
                .map_err(|_| "Gateway's push key is not readable.")?;
            let options = RegistrationOptions::new();
            options.set_scope(SCOPE);
            let registered = self.0.register_with_options(WORKER, &options);
            let registration: ServiceWorkerRegistration = done(Ok(registered)).await?;
            active(&registration).await?;
            let options = PushSubscriptionOptionsInit::new();
            options.set_user_visible_only(true);
            options.set_application_server_key(&Uint8Array::from(bytes.as_slice()));
            let manager = registration.push_manager().map_err(words)?;
            read(&done::<PushSubscription>(manager.subscribe_with_options(&options)).await?)
        }
        .boxed_local()
    }

    fn unsubscribe(&self) -> LocalBoxFuture<'_, Result<(), String>> {
        async move {
            if let Some(held) = self.held().await? {
                done::<JsValue>(held.unsubscribe()).await?;
            }
            Ok(())
        }
        .boxed_local()
    }

    fn device(&self) -> Option<Device> {
        serde_json::from_str(&storage()?.get_item(KEY).ok()??).ok()
    }

    /// A page that blocks storage keeps nothing. Turning push off then only unsubscribes, and the push service tells
    /// Gateway.
    fn keep_device(&self, device: Option<&Device>) {
        let Some(storage) = storage() else { return };
        let kept = match device.and_then(|device| serde_json::to_string(device).ok()) {
            Some(text) => storage.set_item(KEY, &text),
            None => storage.remove_item(KEY),
        };
        if let Err(error) = kept {
            log::warn!("push: {error:?}");
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
