//! Nexus in the browser: GPUI on its web platform, built to WebAssembly (README.md).
//!
//! The page (`web/index.html`, or nexus.inc's workspace page) loads `nexus_web.js`, which runs [`start`]. GPUI draws into
//! the page's one canvas with WebGPU, else WebGL2.

pub mod a11y;
mod accounts;
#[cfg(test)]
mod accounts_tests;
pub mod app;
mod assistant;
mod assistant_place;
#[cfg(target_family = "wasm")]
mod browser;
mod channels;
mod chat;
mod chat_list;
#[cfg(test)]
mod chat_tests;
mod chats;
pub mod cloud;
#[cfg(test)]
mod cloud_tests;
pub mod code;
mod composer;
pub mod conversation;
mod direction;
pub mod fonts;
pub mod gateway;
pub mod health;
pub mod images;
mod inbox;
pub mod lines;
mod mac_keys;
pub mod model_menu;
pub mod notice;
pub mod outbox;
mod paste;
#[cfg(target_family = "wasm")]
mod platform;
pub mod push;
#[cfg(target_family = "wasm")]
mod push_browser;
mod queue;
#[cfg(test)]
mod reading_order_tests;
pub mod route;
mod samples;
pub mod saved;
mod search;
mod session_rows;
mod settings;
mod settings_pages;
mod shell;
mod skills;
mod start;
mod transcript;

/// The fonts the app draws with, Desktop's weights of them. The browser exposes no system fonts to GPUI; [`fonts`]
/// fetches the rest on need.
pub const FONTS: [&[u8]; 5] = [
    include_bytes!("../../desktop/assets/fonts/DMSans-Regular.ttf"),
    include_bytes!("../../desktop/assets/fonts/DMSans-Medium.ttf"),
    include_bytes!("../../desktop/assets/fonts/DMSans-SemiBold.ttf"),
    include_bytes!("../../desktop/assets/fonts/DMSans-Bold.ttf"),
    include_bytes!("../../desktop/assets/fonts/GeistMono-Regular.ttf"),
];

/// Sets up the app's globals and opens its window.
pub fn run(cx: &mut gpui_kit::App) {
    gpui_kit::init(cx);
    mac_keys::bind_for_host(cx);
    let fonts = FONTS.iter().map(|font| std::borrow::Cow::Borrowed(*font)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        log::error!("fonts: {error}");
    }
    #[cfg(target_family = "wasm")]
    fonts::watch(cx);
    composer::bind_keys(cx);
    code::bind_keys(cx);
    search::bind_keys(cx);
    app::open(cx);
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_kit::platform::web_init();
    report_panics();
    // No local machine, CEF or microphone, and the choices in the page's storage (`platform.rs`).
    platform::install();
    // web_init logs at debug, which floods the console with renderer detail.
    log::set_max_level(log::LevelFilter::Info);
    // The canvas fallback also draws Chinese, Japanese and Korean with the browser's fonts: the bundled fonts have
    // no CJK glyphs, and the default fallback covers emoji only.
    let platform = gpui_kit::web::WebPlatform::new_with_backend_and_font_fallback(
        false,
        gpui_kit::web::WebBackendPreference::Auto,
        gpui_kit::web::CanvasFontFallback::EmojiAndCjk,
    );
    // The icons and drawings the app shows, built into the bundle. It has none of Desktop's makers' marks or logos.
    gpui_kit::Application::with_platform(std::rc::Rc::new(platform))
        .with_assets(nexus_desktop_ui::assets::web_icons::WebAssets)
        .run(run);
}

/// After a panic the app cannot go on. The page's boot.js shows a Reload panel; this hook asks it to, through
/// `globalThis.__nexusFatal`. The hook GPUI's web platform set first still writes the panic to the console.
#[cfg(target_family = "wasm")]
fn report_panics() {
    use wasm_bindgen::JsCast;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let fatal = js_sys::Reflect::get(&js_sys::global(), &"__nexusFatal".into())
            .ok()
            .and_then(|fatal| fatal.dyn_into::<js_sys::Function>().ok());
        if let Some(fatal) = fatal {
            fatal.call1(&wasm_bindgen::JsValue::NULL, &info.to_string().into()).ok();
        }
    }));
}

/// Panics on purpose, so the browser tests can check the state a panic leaves (boot.js keeps it as
/// `__nexusPanicForTest`).
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn panic_for_test() {
    panic!("panic_for_test");
}
