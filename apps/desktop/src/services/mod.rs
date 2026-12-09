//! Gateway, config and OS integrations: what the app talks to. No views live here.

pub(crate) mod app_id;
pub(crate) mod artifact_refs;
pub(crate) mod attachments;
pub(crate) mod canon_keys;
pub(crate) mod canon_preview;
pub(crate) mod catalog;
pub(crate) mod channel;
pub(crate) mod client_notices;
pub(crate) mod computer_name;
pub(crate) mod config;
pub(crate) mod connectivity;
pub(crate) mod connector_gap;
pub(crate) mod crash;
pub(crate) mod desktop_settings;
pub(crate) mod dictation;
pub(crate) mod docs;
pub(crate) mod feedback;
pub(crate) mod frame_prefetch;
pub(crate) mod gateway_identity;
pub(crate) mod github_cli;
#[cfg(test)]
pub(crate) mod guest;
pub(crate) mod http;
pub(crate) mod keychain;
pub(crate) mod launch;
pub(crate) mod layout_dump;
// Debug builds only: a release build has no driver socket at all.
#[cfg(debug_assertions)]
pub(crate) mod debug_driver;
pub(crate) mod library;
pub(crate) mod links;
pub(crate) mod live_fields;
pub(crate) mod local_providers_opt_in;
pub(crate) mod local_store;
pub(crate) mod logging;
pub(crate) mod managed;
pub(crate) mod mcp;
pub(crate) mod measure;
pub(crate) mod microphones;
pub(crate) mod model;
pub(crate) mod outbox;
pub(crate) mod owner;
pub(crate) mod paths;
pub(crate) mod redact;
pub(crate) mod resources;
pub(crate) mod revoked;
pub(crate) mod secret_request;
pub(crate) mod server_notice;
pub(crate) mod settings;
pub(crate) mod single_instance;
pub(crate) mod sounds;
#[cfg(unix)]
pub(crate) mod stdio;
pub(crate) mod stream;
pub(crate) mod touch_id;
pub(crate) mod ui_saved;
pub(crate) mod ui_thread;
pub(crate) mod update_recovery;
pub(crate) mod updates;
pub(crate) mod vault_device;
pub(crate) mod wakeups;
pub(crate) mod warm_cache;
pub(crate) mod watchdog;
pub(crate) mod will_sleep;
