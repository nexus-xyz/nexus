//! The page around the canvas: its address and its history. WebAssembly only; [`crate::route`] has the rules.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::images::Offered;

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

/// Adds `path` to the tab's history at `place`, as following a link does.
pub fn push(path: &str, place: u32) {
    if let Some(history) = web_sys::window().and_then(|window| window.history().ok())
        && let Err(error) = history.push_state_with_url(&place.into(), "", Some(path))
    {
        log::warn!("history: {error:?}");
    }
}

/// Puts `path` in place of the address, with no new history entry. The entry stays at `place`.
pub fn replace(path: &str, place: u32) {
    if let Some(history) = web_sys::window().and_then(|window| window.history().ok())
        && let Err(error) = history.replace_state_with_url(&place.into(), "", Some(path))
    {
        log::warn!("history: {error:?}");
    }
}

/// The place [`push`] gave the current history entry; 0 for the entry the page opened on.
pub fn place() -> u32 {
    web_sys::window()
        .and_then(|window| window.history().ok()?.state().ok()?.as_f64())
        .map_or(0, |place| place as u32)
}

/// Moves as the browser's own Back (`-1`) or Forward (`1`) does.
pub fn travel(by: i32) {
    if let Some(history) = web_sys::window().and_then(|window| window.history().ok())
        && let Err(error) = history.go_with_delta(by)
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

/// This page's origin, such as `https://nexus.inc`.
pub fn origin() -> String {
    web_sys::window()
        .and_then(|window| window.location().origin().ok())
        .unwrap_or_default()
}

/// Calls `changed` when the network comes or goes, and when the person looks at the tab again. For the life of the page.
pub fn on_network(changed: impl FnMut() + 'static) {
    let Some(window) = web_sys::window() else { return };
    let listener = Closure::<dyn FnMut()>::new(changed);
    let call = listener.as_ref().unchecked_ref();
    let mut heard = false;
    for event in ["online", "offline", "focus", "pageshow"] {
        heard |= window.add_event_listener_with_callback(event, call).is_ok();
    }
    if let Some(document) = window.document() {
        heard |= document
            .add_event_listener_with_callback("visibilitychange", call)
            .is_ok();
    }
    if heard {
        listener.forget();
    }
}

/// Calls `pasted` with the files of a paste, before the field takes its text. For the life of the page.
pub fn on_file_paste(pasted: impl Fn(Vec<Offered>) + 'static) {
    let Some(window) = web_sys::window() else { return };
    let listener = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |event: web_sys::ClipboardEvent| {
        let Some(items) = event.clipboard_data().map(|data| data.items()) else {
            return;
        };
        // The browser empties the list after this call. The files stay readable.
        let items = (0..items.length()).filter_map(|at| items.get(at));
        let files = items.filter_map(|item| item.get_as_file().ok().flatten());
        pasted(files.map(offered).collect());
    });
    // First on the way down: GPUI's own listener is on the field.
    let first = web_sys::AddEventListenerOptions::new();
    first.set_capture(true);
    let call = listener.as_ref().unchecked_ref();
    if window
        .add_event_listener_with_callback_and_add_event_listener_options("paste", call, &first)
        .is_ok()
    {
        listener.forget();
    }
}

fn offered(file: web_sys::File) -> Offered {
    let media_type = file.type_();
    // Browsers call an image that has no name of its own `image.png`. Desktop's name says more.
    let name = match file.name().strip_prefix("image.") {
        Some(extension) => format!("Pasted image.{extension}"),
        None => file.name(),
    };
    let bytes = wasm_bindgen_futures::JsFuture::from(file.array_buffer());
    Offered {
        name,
        media_type,
        bytes: Box::pin(async move {
            let bytes = bytes.await.map_err(|error| format!("{error:?}"))?;
            Ok(js_sys::Uint8Array::new(&bytes).to_vec())
        }),
    }
}

/// The unsent text this tab kept, by organization. It lives in the tab's own storage: it survives the way through
/// sign-in, and goes with the tab.
pub fn drafts(org: &str) -> Option<String> {
    tab_storage()?.get_item(&drafts_key(org)).ok()?
}

/// Keeps the unsent text of this tab, or with None forgets it. A tab without storage keeps nothing.
pub fn keep_drafts(org: &str, json: Option<&str>) {
    let Some(storage) = tab_storage() else { return };
    let key = drafts_key(org);
    let kept = match json {
        Some(json) => storage.set_item(&key, json),
        None => storage.remove_item(&key),
    };
    if kept.is_err() {
        log::warn!("the unsent text is not kept: this tab's storage is full");
    }
}

fn tab_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

fn drafts_key(org: &str) -> String {
    format!("nexus.drafts.{org}")
}

/// Whether the browser thinks it is online (`navigator.onLine`).
pub fn online() -> bool {
    web_sys::window().is_none_or(|window| window.navigator().on_line())
}

/// Where the bundle keeps its fallback fonts (`crate::fonts`): `globalThis.__nexusFonts`, which boot.js sets from its
/// own address, so the fonts load from the bundle's host on any page.
pub fn fonts_base() -> Option<String> {
    js_sys::Reflect::get(&js_sys::global(), &"__nexusFonts".into())
        .ok()?
        .as_string()
}

/// The body of a GET of `url`, from the bundle's host. Fails on a network error or a status other than 2xx.
pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or("no window")?;
    let response = JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(|error| format!("{error:?}"))?
        .dyn_into::<web_sys::Response>()
        .map_err(|error| format!("{error:?}"))?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(|error| format!("{error:?}"))?)
        .await
        .map_err(|error| format!("{error:?}"))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}
