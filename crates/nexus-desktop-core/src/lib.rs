//! Nexus for desktop's core, with no UI toolkit: what the app keeps in `settings.json` and how it reads and writes it,
//! the administrator's managed policy, the sign-in and this computer's device key in the OS keychain, the preferences
//! that need no plugin, the panel's geometry, the page the app window opens at launch, the background service's rules,
//! what a title bar's double click does, and the terminal window that resumes a conversation. Nexus
//! The desktop app uses it. Nothing here takes an `AppHandle`: what needs the toolkit comes in through a seam the shell provides
//! ([`app::set_version`], [`notify::Notifier`]).

pub use nexus_assistant::{
    agent, agent_approvals, agent_brief, agent_cards, agent_children, agent_compaction, agent_composer,
    agent_conversations, agent_discover, agent_memory, agent_memory_import, agent_privacy, agent_remembered,
    agent_runs_on, agent_texts, agent_thread, agent_trust, agent_vault, agent_watches,
};
pub use nexus_workbench::agent_cli_config;
pub mod agent_sandbox;
pub mod app;
pub mod atomic_file;
pub mod cache;
pub mod chat;
pub use nexus_desktop_values::chat_rewind;
pub use nexus_desktop_values::chat_width;
pub mod cloud;
pub mod crash;
pub mod daily_active;
#[cfg(all(test, target_os = "linux"))]
mod dbus_tests;
pub mod device_key;
#[cfg(windows)]
mod dpapi;
pub mod home_bench;
pub mod hooks;
pub mod install_link;
pub mod keep_awake;
pub mod key_bindings;
pub mod last_path;
pub mod links;
pub mod local_acp;
pub mod machine_label;
pub mod mcp_list;
pub mod metrics;
pub mod notice;
pub mod notify;
pub mod notify_buttons;
pub mod notify_rules;
pub mod notify_text;
pub mod org_locks;
mod os_entries;
pub mod own_keychain;
pub use nexus_desktop_values::page_links;
pub mod pane_layout;
pub use nexus_desktop_values::pane_resize;
pub mod panel;
pub mod path_notices;
pub mod plugins;
pub mod policy;
pub mod prefs;
pub use nexus_desktop_values::presence;
pub mod engine_vault;
pub mod prompt_link;
pub mod provider_keys;
pub mod provider_settings;
pub mod quit;
pub mod sealed_vault;
pub mod secrets;
pub mod servers;
pub mod service;
pub mod session_echo;
pub mod session_history;
pub mod session_readiness;
pub mod session_sync;
pub mod settings;
pub mod settings_file;
pub mod setup_line;
pub mod sharing;
pub mod signals;
pub mod terminal_window;
pub mod title_bar;
pub mod usage;
pub mod vault_import;
pub mod vault_local;
pub mod vault_op;
pub use nexus_desktop_values::web_url;
