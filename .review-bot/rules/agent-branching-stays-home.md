---
title: Keep coding agent branches in their owning module
severity: minor
paths: ["**/*.rs"]
---

Use this rule to review Rust changes that add coding agent logic.
This rule is advisory. Grade findings minor or nit. Never block a merge on this rule.

## What to flag

- New matches or equality checks on an agent variant, id or command outside its owning module.
- A wildcard arm in a match over agents that hides missing cases from the compiler.
- A literal for a fact that `AgentEntry` already supplies.
- A second list of agents, a second agent enum or a table keyed by agent.

## Where the logic belongs

- Keep shared facts and agent definitions in `crates/nexus-agents/`.
- Keep domain logic in that domain's `src/agents/<agent>.rs`.
  See `crates/nexus-local-agents/src/agents/` and `apps/desktop/src/agents/`.
- Keep session behavior in `crates/nexus-workbench/src/harness/<agent>.rs`.
  Keep session agent definitions and conversions with `SessionAgent` in `crates/nexus-session-types/src/event.rs`.
- Keep cloud agent behavior in `crates/nexus-workbench/src/cloud_agent/<agent>.rs`.
  See the `nexus_agents::of!` dispatch in `crates/nexus-workbench/src/cloud_agent/mod.rs`.

Read shared facts with `Agent::entry`.
For a `SessionAgent`, use `coding()` to get its coding agent first.
Dispatch through the domain trait with `of!`, as `crates/nexus-local-agents/src/agents/mod.rs` does.
If the domain needs a trait, name the new branch and the missing trait in the PR body.
Follow the [agent guide](../../crates/nexus-agents/ADDING-AGENTS.md).

## Exceptions

- Code in its owning module, or a branch whose PR body identifies the site and the missing domain trait.
- A new agent's arm in an existing match when the PR adds that agent.
- Tests under `tests/`, in `#[cfg(test)]` modules or in `*_tests.rs`.
- A move that introduces no additional branch, fact or list.
- Comparisons of model, maker or provider ids.
- A check that only distinguishes `SessionAgent::Nexus` from coding agents.
