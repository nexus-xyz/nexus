---
title: Use the coding agent's own permission settings
severity: major
paths: ["crates/**/*.rs", "apps/desktop-next/src/**/*.ts", "apps/desktop-next/src/**/*.tsx", "apps/cli/**/*.rs"]
---

Use this rule to review changes that select a permission mode or answer a coding agent's request.
Nexus has no safety classifier of its own.
If Nexus implements Auto by approving permission requests, it grants Full access.

Nexus's own MCP servers (`nexus`, `nexus_app`, `nexus_browser`) are different: Nexus gates their tools itself.
`tool_policy` in the workbench crate decides each call at the server's dispatch, by the session's live mode.
So each agent's launch config pre-allows these tools, and the workbench allows an agent's ask about them once.
The terminal tools that run commands (`terminal::EXECUTION_TOOLS`) are the exception.
They stay with the agent's own check. Claude Code's Auto relies on its classifier for them.

## What to flag

- Pre-allowing a tool that runs commands or changes state for an agent with its own Auto check,
  when the tool is not one of Nexus's own servers.
  For example, `--allowedTools` for another MCP server's tool can let it skip Claude Code's Auto classifier.
- A setting that skips an agent's own check for its native tools, such as Bash, Edit or Write.
- A pre-allow or a grant of a terminal execution tool (`terminal::EXECUTION_TOOLS`).
- A list of Nexus's tools in a launch config that does not come from `nexus_tools.rs`.
- A tool of Nexus's own servers that has no level in `tool_policy`, or a call path that skips its gate.
- A new automatic answer to a coding agent's permission request for any other tool. Use the agent's own Auto mechanism.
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
Take the tools of Nexus's own servers from `nexus_tools.rs` (`nexus_tools::by_server`, `nexus_tools::delivered`).

- Claude Code uses [`permission_mode`](../../crates/nexus-workbench/src/harness/claude.rs).
  `--allowedTools` names every Nexus tool except `terminal_run`, `terminal_open` and `terminal_input`.
  Its Auto classifier checks the shared terminal tools that start processes or send input.
- Codex uses [`policy`, `reviewer`, `sandbox_policy` and `collaboration_mode`](../../crates/nexus-workbench/src/harness/codex.rs).
  Each Nexus server gets `default_tools_approval_mode` `"approve"`.
- Antigravity uses [`tool_permission`, `sandboxed`, `mode_id` and `acp_mode_id`](../../crates/nexus-workbench/src/harness/antigravity.rs).
  Antigravity applies its own permission mode to `run_command`.
  Its `--settings` allow rules are `mcp(<server>/*)` for the three Nexus servers.
  Terminal tools are unavailable in every mode.
  Sandboxed runs receive only `report_to_parent` when they have a parent.
- The built-in agent uses [`approval_level`](../../crates/nexus-workbench/src/harness/nexus.rs).
- Grok uses [`mode_id` and `auto_setting`](../../crates/nexus-workbench/src/harness/grok.rs) for its MCP tools.
  Ask first uses `ask`. Plan only uses `plan`. The workbench allows Grok's asks about Nexus's tools once.
- OpenCode sets [permission rules](../../crates/nexus-workbench/src/harness/opencode.rs) for the MCP servers it receives.
  Every Nexus tool is `"allow"` in every mode.
  Its plan agent applies its own tool rules when selected.
- Muse Code uses [its permission profile](../../crates/nexus-workbench/src/harness/muse.rs).
  Muse Code's reviewer decides in Auto. Muse Code confirms the active profile.
- GitHub Copilot uses [ACP modes and `allow_all`](../../crates/nexus-workbench/src/harness/copilot.rs).
  Default uses `agent` and `off`. Plan uses `plan` and `off`.
  Auto uses `agent` and `auto`. Copilot reviews tool requests in Auto.
  Full access uses `agent` and `on`. Plan runs without sub-agents.
  `--allow-tool` names every tool of each Nexus server.
- Vibe [sets every Nexus tool](../../crates/nexus-workbench/src/harness/vibe_mcp.rs) to `"always"`.
  A stricter rule of the person's stays.

Read the per-agent settings through `Harness::mode_settings`.
Check the results against `every_agents_mode_settings` in [the mode tests](../../crates/nexus-workbench/src/harness/mode_tests.rs).

## Exceptions

- Tests and direct forwarding of the selected setting or the person's explicit answer.
- Answers to `QUESTION_TOOL` and `PLAN_TOOL`.
- Edits to existing answer paths that add no path or permission.
  See `answers_ask` in `driver.rs`, `Harness::answers_asks` and `allow_pending` in the workbench crate.
- Claude Code's `--allow-dangerously-skip-permissions` flag in `crates/nexus-workbench/src/claude.rs` by itself.
- A pre-allow of a tool of Nexus's own servers, from `nexus_tools.rs`, other than the terminal execution tools.
- A one-time allow for any agent's request to use a tool of Nexus's own servers.
  Nexus's gate decides these calls at dispatch: see `tool_policy::answered_by_nexus`.
- Nexus terminal execution in Plan, Default and Accept Edits, where Nexus stages or refuses each command.
  In Auto, the agent's own Auto mechanism must gate execution.
- A one-time allow for Claude Code's `can_use_tool` request for `terminal_run`, `terminal_open` or `terminal_input`
  when the run has Nexus's terminal grant and Nexus is in Plan, Default or Accept Edits.
  The terminal still stages or refuses the call.
