//! Plain values shared by `nexus-desktop-core` (which reads and saves them) and `nexus-desktop-ui` (which draws with
//! them). No I/O but the clock, so the UI crate builds for WebAssembly too.

pub mod ago;
pub mod chat_rewind;
pub mod chat_width;
pub mod clock;
pub mod page_id;
pub mod page_links;
pub mod pane_resize;
pub mod panel_motion;
pub mod presence;
mod title_bar;
pub mod web_url;

pub use title_bar::DoubleClick;

/// The computer the app runs on, in a session's place and in the lists of places.
pub const THIS_COMPUTER: &str = if cfg!(target_os = "macos") {
    "This Mac"
} else {
    "This computer"
};

/// A maker's name on the rail and in search (`makerName`).
pub fn maker_name(maker: &str) -> String {
    match maker {
        "anthropic" => "Anthropic".into(),
        "openai" => "OpenAI".into(),
        "google" => "Google".into(),
        "xai" => "xAI".into(),
        "deepseek" => "DeepSeek".into(),
        "meta" => "Meta".into(),
        "mistral" => "Mistral".into(),
        "alibaba" => "Alibaba".into(),
        "qwen" => "Qwen".into(),
        "nvidia" => "NVIDIA".into(),
        "zai" | "z-ai" => "Z.ai".into(),
        "zhipu" => "Zhipu".into(),
        "nexus" => "Nexus".into(),
        other => {
            let mut chars = other.chars();
            chars
                .next()
                .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
        }
    }
}
