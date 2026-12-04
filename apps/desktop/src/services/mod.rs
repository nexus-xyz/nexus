//! Gateway, config and OS integrations: what the app talks to. No views live here.

pub(crate) mod app_id;
pub(crate) mod canon_keys;
pub(crate) mod channel;
pub(crate) mod computer_name;
pub(crate) mod config;
pub(crate) mod connectivity;
pub(crate) mod connector_gap;
pub(crate) mod docs;
pub(crate) mod frame_prefetch;
pub(crate) mod github_cli;
pub(crate) mod http;
pub(crate) mod internal_access;
pub(crate) mod keychain;
pub(crate) mod layout_dump;
pub(crate) mod links;
pub(crate) mod live_fields;
pub(crate) mod local_providers_opt_in;
pub(crate) mod local_store;
pub(crate) mod managed;
pub(crate) mod microphones;
pub(crate) mod outbox;
pub(crate) mod owner;
pub(crate) mod redact;
pub(crate) mod resources;
pub(crate) mod secret_request;
pub(crate) mod server_notice;
#[cfg(unix)]
pub(crate) mod stdio;
pub(crate) mod stream;
pub(crate) mod touch_id;
pub(crate) mod ui_thread;
pub(crate) mod update_recovery;
pub(crate) mod vault_device;
pub(crate) mod wakeups;
pub(crate) mod watchdog;
pub(crate) mod will_sleep;
