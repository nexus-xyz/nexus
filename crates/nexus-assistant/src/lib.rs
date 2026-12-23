//! The Assistant for every app of Nexus: the person's own agent, the one `@nexus` is in Slack.
//!
//! - [`agent`]: the agent API's paths, bodies, events and failures. The `agent_*` modules hold one part each: approval
//!   cards, memory, the vault, watches, and so on, with their words.
//! - [`pane`]: a conversation as an app holds it, and what each answer changes. An app sends its [`pane::Call`]s with
//!   its own transport and draws it.
//!
//! No UI toolkit and no I/O. Desktop reaches these modules through `nexus-desktop-core` and `nexus-desktop-models`,
//! under the names they had there.

pub mod agent;
pub mod agent_approvals;
pub mod agent_brief;
pub mod agent_cards;
pub mod agent_children;
pub mod agent_compaction;
pub mod agent_composer;
pub mod agent_conversations;
pub mod agent_discover;
pub mod agent_memory;
pub mod agent_memory_import;
pub mod agent_privacy;
pub mod agent_remembered;
pub mod agent_runs_on;
pub mod agent_texts;
pub mod agent_thread;
pub mod agent_trust;
pub mod agent_vault;
pub mod agent_watches;
pub mod decisions;
pub mod gather;
pub mod pane;
pub mod reactions;
pub mod thread_layout;
pub mod web;
