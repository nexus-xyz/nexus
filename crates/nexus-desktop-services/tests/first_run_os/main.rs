//! The first run's steps that differ by system, tested on each system CI has. `nexus-local-agents` and
//! `nexus-workbench` own this code, but `crates.yml` runs their tests on Linux only. `desktop.yml` runs this crate's
//! tests on Linux, macOS and Windows.
//!
//! - `agent_lookup`: the onboarding journeys' `agent.found` and `agent.not-found` steps (`happy-path-*`,
//!   `no-agent-installed`): Claude Code or Codex on `PATH`, in its install folder, and the login shell's `PATH`.
//! - `cloud_approval`: the connect journeys `first-cloud-session` and `claude-approval-ends-without-approving`:
//!   `claude setup-token` in a pseudo-terminal, which is ConPTY on Windows.

mod agent_lookup;
mod cloud_approval;
