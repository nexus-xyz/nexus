//! What Channels asks of the place it runs in: work off the screen, the choices it keeps, files, and the pace of a wait.
//! Nexus Desktop has the `native` feature. The browser has the page. Without either (the browser app's tests on Linux)
//! choices are not kept and there are no files to pick.

use std::future::Future;

/// The work ended without an answer: it failed, or the app is closing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stopped;

pub(crate) type Answer<T> = std::result::Result<T, Stopped>;

/// Runs `work` off the screen. It runs to its end, even when no one waits for the answer.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn start<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> impl Future<Output = Answer<T>> + 'static {
    use nexus_task::SpawnBoxed as _;
    let job = runtime().spawn_boxed(work);
    async move { job.await.map_err(|_| Stopped) }
}

#[cfg(feature = "native")]
use nexus_desktop_services::runtime::runtime;

/// The browser app's tests on Linux: the client's requests need Tokio there.
#[cfg(all(not(target_family = "wasm"), not(feature = "native")))]
fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a Tokio runtime")
    });
    &RUNTIME
}

/// The same on the page, which has one thread.
#[cfg(target_family = "wasm")]
pub(crate) fn start<T: 'static>(work: impl Future<Output = T> + 'static) -> impl Future<Output = Answer<T>> + 'static {
    let (done, answer) = futures::channel::oneshot::channel();
    wasm_bindgen_futures::spawn_local(async move {
        // No one waits for it any more.
        let _ = done.send(work.await);
    });
    async move { answer.await.map_err(|_| Stopped) }
}

#[cfg(feature = "native")]
mod place {
    pub(crate) use nexus_desktop_services::paths::{
        board_groups, board_pane_width, board_unread, dismiss_slack_intro, new_design, save_board_groups,
        save_board_pane_width, save_board_unread,
    };
    pub(crate) use nexus_desktop_services::wakeups::pace;
}

#[cfg(not(feature = "native"))]
mod place {
    use gpui_kit::AsyncApp;
    use serde_json::{Map, Value};
    use std::time::Duration;

    /// The page's storage key for what a person arranged in Channels. Its fields have the names that Desktop's
    /// `settings.json` gives them.
    #[cfg(target_family = "wasm")]
    const KEY: &str = "nexus.channels";

    #[cfg(target_family = "wasm")]
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    fn kept() -> Map<String, Value> {
        #[cfg(target_family = "wasm")]
        if let Some(text) = storage().and_then(|storage| storage.get_item(KEY).ok()?)
            && let Ok(Value::Object(kept)) = serde_json::from_str(&text)
        {
            return kept;
        }
        Map::new()
    }

    fn keep(change: impl FnOnce(&mut Map<String, Value>)) {
        let mut kept = kept();
        change(&mut kept);
        #[cfg(target_family = "wasm")]
        if storage().is_none_or(|storage| storage.set_item(KEY, &Value::Object(kept).to_string()).is_err()) {
            log::warn!("the browser did not keep a change to Channels");
        }
    }

    /// `field`'s value for one Board and person.
    fn scoped(field: &str, scope: &str) -> Option<Value> {
        kept().get(field)?.get(scope).cloned()
    }

    fn keep_scoped(field: &str, scope: &str, value: Option<Value>) {
        keep(|kept| {
            let entry = kept
                .entry(field)
                .and_modify(|scopes| {
                    if !scopes.is_object() {
                        *scopes = Value::Object(Map::new());
                    }
                })
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(scopes) = entry.as_object_mut() {
                match value {
                    Some(value) => scopes.insert(scope.to_owned(), value),
                    None => scopes.remove(scope),
                };
            }
        });
    }

    pub(crate) fn board_groups(scope: &str) -> Option<Value> {
        scoped("boardGroups", scope)
    }

    pub(crate) fn save_board_groups(scope: &str, value: Value) {
        let empty = value.as_array().is_some_and(Vec::is_empty);
        keep_scoped("boardGroups", scope, (!empty).then_some(value));
    }

    pub(crate) fn board_unread(scope: &str) -> Option<Value> {
        scoped("boardUnread", scope)
    }

    pub(crate) fn save_board_unread(scope: &str, value: Value) {
        keep_scoped("boardUnread", scope, Some(value));
    }

    pub(crate) fn dismiss_slack_intro(scope: &str) {
        keep_scoped("dismissedSlackIntros", scope, Some(true.into()));
    }

    pub(crate) fn board_pane_width() -> Option<f32> {
        let width = kept().get("boardPaneWidth")?.as_f64()? as f32;
        (width.is_finite() && width > 0.).then_some(width)
    }

    pub(crate) fn save_board_pane_width(width: Option<f32>) {
        keep(|kept| {
            match width.filter(|width| width.is_finite() && *width > 0.) {
                Some(width) => kept.insert("boardPaneWidth".into(), (width.round() as i64).into()),
                None => kept.remove("boardPaneWidth"),
            };
        });
    }

    /// The browser has Desktop's classic sidebar only.
    pub(crate) fn new_design() -> bool {
        false
    }

    /// A browser slows a hidden page's timers down by itself.
    pub(crate) fn pace(focused: Duration, _: &AsyncApp) -> Duration {
        focused
    }
}

pub(crate) use place::*;

/// A file the person picked or pasted to send.
pub(crate) enum Picked {
    #[cfg(feature = "native")]
    Path(std::path::PathBuf),
    File {
        name: String,
        bytes: Vec<u8>,
    },
    #[cfg(target_family = "wasm")]
    Clipboard(nexus_desktop_ui::message_file::Offered),
    Problem(&'static str),
}

impl Picked {
    /// Its name and what is in it. Inside [`start`] only.
    pub(crate) async fn read(self) -> Result<(String, Vec<u8>), String> {
        match self {
            #[cfg(feature = "native")]
            Self::Path(path) => {
                let name = path.file_name().ok_or("Select a file.")?.to_string_lossy().into_owned();
                let data = nexus_task::spawn_blocking(move || read_file(path))
                    .await
                    .map_err(|_| "Could not read the file.")??;
                Ok((name, data))
            }
            #[cfg(target_family = "wasm")]
            Self::Clipboard(image) => Ok((
                image.name,
                image.bytes.await.map_err(|_| "Could not read the pasted image.")?,
            )),
            Self::File { name, bytes } => Ok((name, bytes)),
            Self::Problem(problem) => Err(problem.into()),
        }
    }
}

#[cfg(feature = "native")]
fn read_file(path: std::path::PathBuf) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    const MAX: u64 = nexus_board_client::MAX_ATTACHMENT_BYTES;
    if !path.is_file() {
        return Err("Select a regular file.".into());
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX {
        return Err("Files can be up to 4 MB.".into());
    }
    Ok(data)
}

/// The computer's file dialogs.
#[cfg(feature = "native")]
pub(crate) mod files {
    use super::Picked;
    use gpui_kit::{App, PathPromptOptions};

    /// Asks for one file. None: the person closed the dialog.
    pub(crate) fn pick(cx: &App) -> impl Future<Output = Option<Picked>> + 'static {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        async move {
            let paths = picked.await.ok()?.ok()??;
            paths.into_iter().next().map(Picked::Path)
        }
    }

    pub(crate) fn save(name: String, bytes: Vec<u8>, cx: &mut App) -> Result<(), String> {
        nexus_desktop_services::attachments::download(name, Some(bytes.into()), None, cx);
        Ok(())
    }
}

/// The browser app's tests on Linux have no files to pick and nowhere to save.
#[cfg(all(not(feature = "native"), not(target_family = "wasm")))]
pub(crate) mod files {
    use super::Picked;
    use gpui_kit::App;

    pub(crate) fn pick(_: &App) -> impl Future<Output = Option<Picked>> + 'static {
        std::future::ready(None)
    }

    pub(crate) fn save(_: String, _: Vec<u8>, _: &mut App) -> Result<(), String> {
        Err(super::NOT_SAVED.into())
    }
}

#[cfg(not(feature = "native"))]
const NOT_SAVED: &str = "The browser did not save the file. Try again.";

/// The page's file dialog and its downloads.
#[cfg(all(target_family = "wasm", not(feature = "native")))]
pub(crate) mod files {
    use super::Picked;
    use gpui_kit::App;
    use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

    /// Asks for one file. None: the person closed the dialog. Call it from a click: a browser opens no dialog without.
    pub(crate) fn pick(_: &App) -> impl Future<Output = Option<Picked>> + 'static {
        let asked = ask();
        async move {
            let (input, answered, _listener) = asked?;
            answered.await.ok()?;
            let file = input.files()?.get(0)?;
            if file.size() > nexus_board_client::MAX_ATTACHMENT_BYTES as f64 {
                return Some(Picked::Problem("Files can be up to 4 MB."));
            }
            let name = file.name();
            let Ok(buffer) = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await else {
                return Some(Picked::Problem("Could not read the file."));
            };
            let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
            Some(Picked::File { name, bytes })
        }
    }

    type Asked = (
        web_sys::HtmlInputElement,
        futures::channel::oneshot::Receiver<()>,
        Closure<dyn FnMut()>,
    );

    /// Opens the dialog, and hears when it closes: with a file, or with none.
    fn ask() -> Option<Asked> {
        let document = web_sys::window()?.document()?;
        let input: web_sys::HtmlInputElement = document.create_element("input").ok()?.dyn_into().ok()?;
        input.set_type("file");
        let (done, answered) = futures::channel::oneshot::channel();
        let mut done = Some(done);
        let listener = Closure::<dyn FnMut()>::new(move || {
            if let Some(done) = done.take() {
                let _ = done.send(());
            }
        });
        for event in ["change", "cancel"] {
            input
                .add_event_listener_with_callback(event, listener.as_ref().unchecked_ref())
                .ok()?;
        }
        input.click();
        Some((input, answered, listener))
    }

    /// Hands `bytes` to the browser's downloads as `name`.
    pub(crate) fn save(name: String, bytes: Vec<u8>, _: &mut App) -> Result<(), String> {
        download(&name, &bytes).map_err(|error| {
            log::warn!("download: {error:?}");
            super::NOT_SAVED.into()
        })
    }

    fn download(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or(JsValue::NULL)?;
        // Always a plain download: a page that someone sent must never open as one of ours.
        let kind = web_sys::BlobPropertyBag::new();
        kind.set_type("application/octet-stream");
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &kind)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let link: web_sys::HtmlAnchorElement = document.create_element("a")?.unchecked_into();
        link.set_href(&url);
        link.set_download(name);
        link.click();
        web_sys::Url::revoke_object_url(&url)
    }
}
