//! Gateway, config and OS integrations: what the app talks to. No views live here.

pub(crate) mod app_id;
pub(crate) mod computer_name;
pub(crate) mod config;
pub(crate) mod connectivity;
pub(crate) mod github_cli;
pub(crate) mod http;
pub(crate) mod keychain;
pub(crate) mod local_store;
pub(crate) mod outbox;
pub(crate) mod secret_request;
pub(crate) mod stream;
pub(crate) mod touch_id;
pub(crate) mod ui_thread;
pub(crate) mod update_recovery;
pub(crate) mod vault_device;
pub(crate) mod wakeups;
pub(crate) mod watchdog;
