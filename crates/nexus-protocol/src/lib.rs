//! The Nexus core protocol, version 2: the messages between a server (the engine, `nexus-host`, or Gateway) and every
//! app that shows or drives its sessions. The spec is `docs/protocol/README.md`.
//!
//! These Rust types are the schema's source. [`schema::protocol_json`] turns them into `protocol.json`, and the
//! TypeScript types come from that file. A change here is a change to a public contract: inside version 2, every change
//! adds (an operation, an optional field, an enum value, an error code).
//!
//! - [`envelope`]: the four message shapes.
//! - [`hello`]: the first frame each way, versions, features and limits.
//! - [`error`]: the error object and its codes.
//! - [`ops`]: the operation table, and [`args`] for each operation's arguments and answer.
//! - [`prompt_events`]: what a prompt shows and which answers it takes, by its event.
//! - [`rows`], [`turns`] and [`session`]: rows, turns and prompts, and what subscriptions push.
//! - [`details`]: what a list on the person's own computer shows beyond a row.
//! - [`start`]: a new session's intent, the start it resolves to, and the values the caller may pick.
//! - [`workspace`] and [`terminals`]: a session's files, changes and git state, and its terminals.
//! - [`agent_work`]: the agent's tasks, its context, its connection, and the files and the folder it works on.
//! - [`agents`]: the coding agents of a server, their accounts and what is left of their plans.
//! - [`agent_installs`]: installing and updating those agents on the person's computer.
//! - [`extras`]: large saves, a session's pull requests and its project's commands.
//! - [`facts`]: small facts of rows, prompts and streamed text.
//! - [`first_message`]: what a session starts with, until it has its first event.
//! - [`git_setup`]: a repository, a name to commit with, remotes, and drafted words.
//! - [`engine_settings`]: what the person set for the engine of their computer.
//! - [`engine_update`]: what an update of the engine waits for.
//! - [`mcp_servers`]: the person's own MCP servers on their computer.
//! - [`pull_requests`]: a pull request as its code host has it now, and what the person does on it.
//! - [`folders`]: the folders of the engine's computer.
//! - [`machines`]: the cloud machines that sessions run on.
//! - [`project_settings`]: a project's name, its place in the list and its setup script.
//! - [`own_worktrees`]: folders of an older app that become the sessions' own.
//! - [`projects`]: the list of projects as it changes, and the clones that become projects.
//! - [`schedules`]: the scheduled sessions of the engine's computer.
//! - [`shared_memory`]: the notes that a person's agents share on their computer.
//! - [`cloud_notes`]: the ones that go with a new cloud session.
//! - [`turn_events`]: how a turn ended and what it gave, by the session's events.
//! - [`wire`]: the wire rules every type follows.
//! - [`lint`] and [`compat`]: the checks on `protocol.json`: the wire rules, and no breaking change to a stable operation.
//! - [`conformance`]: the scenario format and runner every server and client library must pass.
//! - [`fuzz`]: broken frames, to test a server's reader with.

pub mod agent_installs;
pub mod agent_work;
pub mod agents;
pub mod args;
pub mod cancel_start;
pub mod cloud_notes;
pub mod compat;
pub mod conformance;
pub mod custom_agents;
pub mod delete_file;
pub mod details;
pub mod engine_settings;
pub mod engine_update;
pub mod envelope;
pub mod error;
pub mod extras;
pub mod facts;
pub mod first_message;
pub mod folders;
pub mod fuzz;
pub mod git_setup;
pub mod hello;
pub mod lint;
pub mod machines;
pub mod mcp_servers;
pub mod ops;
pub mod own_worktrees;
pub mod project_files;
pub mod project_settings;
pub mod projects;
pub mod prompt_events;
pub mod pull_requests;
pub mod related;
pub mod requests;
pub mod rewind;
pub mod rows;
pub mod schedules;
pub mod schema;
pub mod session;
pub mod session_directory;
pub mod shared_memory;
pub mod start;
pub mod terminals;
pub mod turn_events;
pub mod turns;
pub mod wire;
pub mod workspace;

pub use envelope::{Call, ClientFrame, Push, ServerFrame};
pub use error::ErrorObject;
pub use hello::{ClientHello, PROTOCOL_VERSION, ServerHello};
pub use ops::Operation;
