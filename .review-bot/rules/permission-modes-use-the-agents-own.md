---
title: Use the coding agent's own permission settings
severity: major
paths: ["crates/**/*.rs", "apps/desktop-next/src/**/*.ts", "apps/desktop-next/src/**/*.tsx", "apps/cli/**/*.rs"]
---

Use this rule to review changes that select a permission mode or answer a coding agent's request.
Nexus has no safety classifier of its own.
If Nexus implements Auto by approving permission requests, it grants Full access.

## What to flag

- Pre-allowing a tool that runs commands or changes state for an agent with its own Auto check.
  For example, `--allowedTools` can let a tool skip Claude Code's Auto classifier.
- An Antigravity grant to a tool that is not read-only: a grant skips Antigravity's check, at least in Auto and Default.
- A new automatic answer to a coding agent's permission request. Use the agent's own Auto mechanism.
- An answer that grants more than the person chose, such as a session grant after a one-time approval.
- A setting looser than the selected mode. Use a stricter fallback if the agent rejects the requested setting.
- A setting that depends on a sandbox the run lacks.
- A child or scheduled session that exceeds its inherited mode.
- A fallback that leaves the person unaware of the mode in use.

## Where to put the mapping

Use the coding agent's native mode, run settings or classifier.
Keep each mapping in its own file under `crates/nexus-workbench/src/harness/`.
Show the effective mode if the agent uses a different setting.
Account policy can override the requested mode.
Report once when the agent cannot confirm the mode.

- Claude Code uses [`permission_mode`](../../crates/nexus-workbench/src/harness/claude.rs).
  Its Auto classifier checks the shared terminal tools that start processes or send input.
- Codex uses [`policy`, `reviewer`, `sandbox_policy` and `collaboration_mode`](../../crates/nexus-workbench/src/harness/codex.rs).
- Antigravity uses [`tool_permission`, `sandboxed`, `mode_id` and `acp_mode_id`](../../crates/nexus-workbench/src/harness/antigravity.rs).
  Antigravity applies its own permission mode to `run_command` and the `nexus_app` subsession tools.
  Terminal tools are unavailable in every mode.
  When the person adds the Nexus tool grants in Settings, read-only tools run without an Antigravity prompt.
  Sandboxed runs receive only `report_to_parent` when they have a parent.
- The built-in agent uses [`approval_level`](../../crates/nexus-workbench/src/harness/nexus.rs).
- Grok uses [`mode_id` and `auto_setting`](../../crates/nexus-workbench/src/harness/grok.rs) for its MCP tools.
  Ask first uses `ask`. Grok's own Auto-review decides `nexus_app` calls in Auto. Plan only uses `plan`.
- OpenCode sets [permission rules](../../crates/nexus-workbench/src/harness/opencode.rs) for the MCP servers it receives.
  Its plan agent applies its own tool rules when selected.
  When the person enables read-only tools in Settings, the built-in read-only exceptions follow the server wildcards.
- Muse Code uses [its permission profile](../../crates/nexus-workbench/src/harness/muse.rs).
  Muse Code's reviewer decides in Auto. Muse Code confirms the active profile.
- GitHub Copilot uses [ACP modes and `allow_all`](../../crates/nexus-workbench/src/harness/copilot.rs).
  Default uses `agent` and `off`. Plan uses `plan` and `off`.
  Auto uses `agent` and `auto`. Copilot reviews tool requests in Auto.
  Full access uses `agent` and `on`. Plan runs without sub-agents.
  Only Nexus read-only tools receive command-line grants.

Read the per-agent settings through `Harness::mode_settings`.
Check the results against `every_agents_mode_settings` in [the mode tests](../../crates/nexus-workbench/src/harness/mode_tests.rs).

## Exceptions

- Tests and direct forwarding of the selected setting or the person's explicit answer.
- Answers to `QUESTION_TOOL` and `PLAN_TOOL`.
- Edits to existing answer paths that add no path or permission.
  See `answers_ask` in `driver.rs`, `Harness::answers_asks` and `allow_pending` in the workbench crate.
- Claude Code's `--allow-dangerously-skip-permissions` flag in `crates/nexus-workbench/src/claude.rs` by itself.
- Nexus terminal execution in Plan, Default and Accept Edits, where Nexus stages or refuses each command.
  In Auto, the agent's own Auto mechanism must gate execution.
- A one-time allow for Claude Code's `can_use_tool` request for `terminal_run`, `terminal_open` or `terminal_input`
  when the run has Nexus's terminal grant and Nexus is in Plan, Default or Accept Edits.
  The terminal still stages or refuses the call.
- A one-time allow for any agent's request to use a tool of Nexus's own servers (`nexus_app`, `nexus`, `nexus_browser`).
  Nexus's gate decides these calls at dispatch by the live mode: see `tool_policy` in the workbench crate.
  The terminal execution tools are not part of this exception. In Auto, the agent's own check still gates them.
