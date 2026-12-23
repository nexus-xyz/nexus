//! The page around the canvas: its address and its history. WebAssembly only; [`crate::route`] has the rules.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use nexus_desktop_ui::message_file::DATA_FILE_TYPES;
use nexus_desktop_ui::message_image::{IMAGE_TYPES, fitted};
use nexus_desktop_ui::palette::ThemeChoice;

use crate::images::{Files, Offered};

/// The URL's path, such as `/acme/sessions/cs_1`. It keeps the conversation the URL names, the one parameter that
/// `route::Route` reads.
pub fn path() -> String {
    let path = web_sys::window()
        .and_then(|window| window.location().pathname().ok())
        .unwrap_or_default();
    match crate::gateway::query(crate::route::CONVERSATION) {
        Some(id) => format!("{path}?{}={id}", crate::route::CONVERSATION),
        None => path,
    }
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

/// Whether the person looks at another tab, or at another app that covers this one.
pub fn hidden() -> bool {
    let document = web_sys::window().and_then(|window| window.document());
    document.is_some_and(|document| document.hidden())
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

/// Calls `changed` when another tab of nexus.inc keeps something in the storage both share. For the life of the page.
pub fn on_storage(changed: impl FnMut() + 'static) {
    let Some(window) = web_sys::window() else { return };
    let listener = Closure::<dyn FnMut()>::new(changed);
    if window
        .add_event_listener_with_callback("storage", listener.as_ref().unchecked_ref())
        .is_ok()
    {
        listener.forget();
    }
}

/// Gives the browser's own bars the colour of `theme`. The page has a `theme-color` for a light system and one for a
/// dark one; a picked theme uses its own whatever the system asks for.
pub fn tint(theme: ThemeChoice) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    for (scheme, choice) in [("light", ThemeChoice::Light), ("dark", ThemeChoice::Dark)] {
        // The mark keeps which is which once `media` says something else.
        let of_scheme = format!(
            "meta[name=theme-color][data-scheme={scheme}], meta[name=theme-color][media='(prefers-color-scheme: {scheme})']"
        );
        let Ok(Some(meta)) = document.query_selector(&of_scheme) else {
            continue;
        };
        let media = match theme {
            ThemeChoice::System => format!("(prefers-color-scheme: {scheme})"),
            picked if picked == choice => "all".into(),
            _ => "not all".into(),
        };
        if meta.set_attribute("data-scheme", scheme).is_err() || meta.set_attribute("media", &media).is_err() {
            log::warn!("the browser's bars keep their colour");
        }
    }
}

/// Calls `pasted` with the files of a paste, and whether it has text too, before the field takes that. For the life of
/// the page.
pub fn on_file_paste(pasted: impl Fn(Vec<Offered>, bool) + 'static) {
    let Some(window) = web_sys::window() else { return };
    let listener = Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |event: web_sys::ClipboardEvent| {
        let Some(data) = event.clipboard_data() else { return };
        let words = data.get_data("text/plain").is_ok_and(|text| !text.is_empty());
        let items = data.items();
        // The browser empties the list after this call. The files stay readable.
        let items = (0..items.length()).filter_map(|at| items.get(at));
        let files = items.filter_map(|item| item.get_as_file().ok().flatten());
        pasted(files.map(pasted_file).collect(), words);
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

/// The page's file input, which [`pick_files`] presses.
const PICKER: &str = "nexus-files";

/// Calls `heard` for files the person drags over the page, drops on it, or picks. For the life of the page.
pub fn on_files(heard: impl Fn(Files) + Clone + 'static) {
    let Some(window) = web_sys::window() else { return };
    let dragged = heard.clone();
    let listener = Closure::<dyn FnMut(web_sys::DragEvent)>::new(move |event: web_sys::DragEvent| {
        let Some(data) = event.data_transfer() else { return };
        // Text dragged over the page is not ours.
        if !data.types().includes(&"Files".into(), 0) {
            return;
        }
        event.prevent_default();
        match event.type_().as_str() {
            "drop" => dragged(Files::Given(listed(data.files()))),
            // Left for another window. Between two parts of the page, the event names the next part.
            "dragleave" if event.related_target().is_none() => dragged(Files::Dragged(false)),
            "dragleave" => {}
            _ => {
                data.set_drop_effect("copy");
                dragged(Files::Dragged(true));
            }
        }
    });
    let call = listener.as_ref().unchecked_ref();
    let mut kept = false;
    for event in ["dragenter", "dragover", "dragleave", "drop"] {
        kept |= window.add_event_listener_with_callback(event, call).is_ok();
    }
    if kept {
        listener.forget();
    }
    if let Err(error) = add_picker(heard) {
        log::warn!("file picker: {error:?}");
    }
}

/// Puts the hidden file input in the page. It stays: Safari forgets one that is not in the page while it is open.
fn add_picker(heard: impl Fn(Files) + 'static) -> Result<(), wasm_bindgen::JsValue> {
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("no document")?;
    let input: web_sys::HtmlInputElement = document.create_element("input")?.dyn_into()?;
    input.set_type("file");
    input.set_id(PICKER);
    input.set_multiple(true);
    input.set_hidden(true);
    let types = IMAGE_TYPES.iter().map(|kind| (*kind).to_owned());
    let types = types.chain(DATA_FILE_TYPES.iter().map(|(extension, _)| format!(".{extension}")));
    input.set_accept(&types.collect::<Vec<_>>().join(","));
    let picked = input.clone();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let files = listed(picked.files());
        // Else the same file picked again changes nothing, and nobody hears it.
        picked.set_value("");
        heard(Files::Given(files));
    });
    input.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref())?;
    listener.forget();
    document.body().ok_or("no body")?.append_child(&input)?;
    Ok(())
}

/// Opens the browser's file picker. Only inside a press or a key: the browser refuses it later.
pub fn pick_files() {
    let input = web_sys::window()
        .and_then(|window| window.document()?.get_element_by_id(PICKER))
        .and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok());
    match input {
        Some(input) => input.click(),
        None => log::warn!("file picker: it is not in the page"),
    }
}

fn listed(files: Option<web_sys::FileList>) -> Vec<Offered> {
    let files = files
        .iter()
        .flat_map(|files| (0..files.length()).filter_map(move |at| files.get(at)));
    files.map(offered).collect()
}

/// Browsers call an image that has no name of its own `image.png`. Desktop's name says more.
fn pasted_file(file: web_sys::File) -> Offered {
    let mut offered = offered(file);
    if let Some(extension) = offered.name.strip_prefix("image.") {
        offered.name = format!("Pasted image.{extension}");
    }
    offered
}

fn offered(file: web_sys::File) -> Offered {
    let (name, media_type, size) = (file.name(), file.type_(), file.size() as usize);
    let bytes = wasm_bindgen_futures::JsFuture::from(file.array_buffer());
    Offered {
        name,
        media_type,
        size,
        bytes: Box::pin(async move {
            let bytes = bytes.await.map_err(|error| format!("{error:?}"))?;
            Ok(js_sys::Uint8Array::new(&bytes).to_vec())
        }),
    }
}

/// An image no larger than `side` on a side, with its type. None: it is that small, or the browser cannot read it.
/// The app could draw it smaller itself, but the page would stand still for seconds.
pub async fn smaller(media_type: &str, bytes: &[u8], side: u32) -> Option<(String, Vec<u8>)> {
    match draw_smaller(media_type, bytes, side).await {
        Ok(image) => image,
        Err(error) => {
            log::warn!("image: {error:?}");
            None
        }
    }
}

async fn draw_smaller(
    media_type: &str,
    bytes: &[u8],
    side: u32,
) -> Result<Option<(String, Vec<u8>)>, wasm_bindgen::JsValue> {
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or("no window")?;
    let kind = web_sys::BlobPropertyBag::new();
    kind.set_type(media_type);
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &kind)?;
    let whole: web_sys::ImageBitmap = JsFuture::from(window.create_image_bitmap_with_blob(&blob)?)
        .await?
        .dyn_into()?;
    let (width, height) = fitted(whole.width(), whole.height(), side);
    if width == whole.width() {
        return Ok(None);
    }
    let options = web_sys::ImageBitmapOptions::new();
    options.set_resize_width(width);
    options.set_resize_height(height);
    options.set_resize_quality(web_sys::ResizeQuality::High);
    let small = window.create_image_bitmap_with_blob_and_image_bitmap_options(&blob, &options)?;
    let small: web_sys::ImageBitmap = JsFuture::from(small).await?.dyn_into()?;
    let canvas = web_sys::OffscreenCanvas::new(width, height)?;
    let context = canvas.get_context("2d")?.ok_or("no canvas")?;
    let context: web_sys::OffscreenCanvasRenderingContext2d = context.dyn_into()?;
    context.draw_image_with_image_bitmap_and_dw_and_dh(&small, 0., 0., width.into(), height.into())?;
    let kind = web_sys::ImageEncodeOptions::new();
    kind.set_type(media_type);
    kind.set_quality(0.92);
    let blob: web_sys::Blob = JsFuture::from(canvas.convert_to_blob_with_options(&kind)?)
        .await?
        .dyn_into()?;
    let bytes = JsFuture::from(blob.array_buffer()).await?;
    // Safari writes no WebP: it gives a PNG then.
    Ok(Some((blob.type_(), js_sys::Uint8Array::new(&bytes).to_vec())))
}

/// Calls `leaves` before the page goes away: a reload, another address, or a closed tab. For the life of the page.
pub fn on_leave(leaves: impl FnMut() + 'static) {
    let Some(window) = web_sys::window() else { return };
    let listener = Closure::<dyn FnMut()>::new(leaves);
    if window
        .add_event_listener_with_callback("pagehide", listener.as_ref().unchecked_ref())
        .is_ok()
    {
        listener.forget();
    }
}

/// What this tab kept for its next page (`composer::Kept`), by organization. It lives in the tab's own storage: it
/// survives the way through sign-in, and goes with the tab.
pub fn drafts(org: &str) -> Option<String> {
    tab_storage()?.get_item(&drafts_key(org)).ok()?
}

/// Keeps it for this tab, or with None forgets it. A tab without storage keeps nothing.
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
