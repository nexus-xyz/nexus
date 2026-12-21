//! The page around the canvas: its address and its history. WebAssembly only; [`crate::route`] has the rules.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

/// The URL's path, such as `/acme/sessions/cs_1`.
pub fn path() -> String {
    web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .unwrap_or_default()
}

/// The `content` of the page's `<meta name="nexus-base">`, if it has one.
pub fn base_meta() -> Option<String> {
    web_sys::window()?
        .document()?
        .query_selector(r#"meta[name="nexus-base"]"#)
        .ok()??
        .get_attribute("content")
}

/// This page's path, query and fragment: where sign-in brings the person back to.
pub fn here() -> String {
    let Some(location) = web_sys::window().map(|window| window.location()) else {
        return String::new();
    };
    let part = |part: Result<String, wasm_bindgen::JsValue>| part.unwrap_or_default();
    format!(
        "{}{}{}",
        part(location.pathname()),
        part(location.search()),
        part(location.hash())
    )
}

/// The text of the page's `<script id="nexus-boot" type="application/json">`, if it has one (`route::Boot`).
pub fn boot_json() -> Option<String> {
    web_sys::window()?
        .document()?
        .get_element_by_id("nexus-boot")?
        .text_content()
}

/// Adds `path` to the tab's history, as following a link does.
pub fn push(path: &str) {
    if let Some(history) = web_sys::window().and_then(|window| window.history().ok())
        && let Err(error) = history.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(path))
    {
        log::warn!("history: {error:?}");
    }
}

/// Puts `path` in place of the address, with no new history entry.
pub fn replace(path: &str) {
    if let Some(history) = web_sys::window().and_then(|window| window.history().ok())
        && let Err(error) = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(path))
    {
        log::warn!("history: {error:?}");
    }
}

/// Calls `changed` each time Back or Forward changes the address. For the life of the page.
pub fn on_history(changed: impl FnMut() + 'static) {
    let Some(window) = web_sys::window() else { return };
    let listener = Closure::<dyn FnMut()>::new(changed);
    if window
        .add_event_listener_with_callback("popstate", listener.as_ref().unchecked_ref())
        .is_ok()
    {
        listener.forget();
    }
}

/// Whether the browser thinks it is online (`navigator.onLine`).
pub fn online() -> bool {
    web_sys::window().is_none_or(|window| window.navigator().on_line())
}
