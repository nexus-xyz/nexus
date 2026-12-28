# {{plan_agents}} without Gateway

These coding agents use the provider set up in the agent.
Read this page when the person asks about one of them. `coding-agents` has `nexus agents` and `nexus mcp`.

## Antigravity

`nexus agy` starts Google's Antigravity (`agy`) on the person's own Google AI plan.

```sh
nexus agy -p "hello"    # arguments go to agy unchanged
```

- To resume a conversation, put `agy`'s own `--conversation <id>` after `--`.
- Its calls go straight to Google. Nexus records the session and, when it can read them, its token counts, and charges nothing.
- `--api` and `--model auto` are refused with `route_unsupported` or a usage error. Name a model by `agy`'s own id.
- `agy` signs in on its first start. Nexus does not check that sign-in.
- It does not start while `~/.gemini/antigravity-cli/settings.json` sets `modelProvider`, which selects an API key. Removing that key fixes it.
- It gets no page instructions and no skills from Nexus.

Nexus Desktop sessions with Antigravity 1.5.24 or later can use subsession tools.
Antigravity applies its own permission mode to these calls. Nexus passes its approval requests to you.
Antigravity runs shell commands with `run_command`. Terminal tools are unavailable.
A sandboxed subsession can only use `report_to_parent`.

## Grok

Install the official Grok CLI and run `grok login` in your terminal.
Start `nexus grok`, or select Grok on this computer in Nexus Desktop.
Gateway records sessions when your organization allows subscriptions.
Use `nexus sessions start "Review this project" --agent grok` for a Desktop session from the terminal.

- Continue a CLI conversation with `nexus grok -- --resume <id>`.
- In Desktop, answer tool requests in the session. Press Esc to cancel the current turn.
- Grok checks your local sign-in when opening a conversation. Nexus does not read your Grok credentials.
- Nexus disables API-key authentication and checks the effective Grok configuration before launch.
- If a profile overrides model billing or identity, select a personal profile with `GROK_HOME`.
  Run `grok login` in that profile first.

On this computer, Grok can use `nexus_app` for subsessions and the shared Terminal.
Ask first asks for each app tool call. Grok's own Auto-review decides which `nexus_app` calls need approval in Auto.
In Plan only, Grok can ask to call MCP tools.
Plan only blocks agent commands in the shared Terminal and prevents scheduling, archiving, or stopping sessions.
Grok keeps its own shell when shared terminal tools are available. Nexus records those commands in Terminal history.
If Grok lacks ACP HTTP support, it keeps its own shell. Update Grok to use the app tools.
Older conversations keep the tool instructions from when they started.

Grok documents its [installation](https://docs.x.ai/build/overview),
[credential precedence](https://docs.x.ai/build/enterprise) and [ACP interface](https://docs.x.ai/build/cli/headless-scripting).

## OpenCode

See the `opencode` topic for OpenCode billing, sessions, and tools.

## Mistral Vibe

Install the [Mistral Vibe CLI](https://docs.mistral.ai/vibe/code/cli) on macOS, Linux or Windows.
Run `vibe --setup` in a terminal and sign in to Mistral in your browser.
Before the first prompt, Nexus asks Vibe how it will pay.
If Vibe reports API access, which Mistral bills per use, Nexus stops the session.
If Vibe gives no clear answer in time, the session starts, and Nexus cannot confirm that a plan pays.
To check the account, run `vibe`, then `/whoami`.
Select Mistral Vibe in Nexus Desktop to run a session on this computer.
To start a local session from a terminal, run `nexus sessions start "Review this project" --agent vibe`.

## GitHub Copilot

Install the [GitHub Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli).
Run `copilot login` in a terminal and sign in to GitHub. Copilot uses your own Copilot plan.

In Nexus Desktop, right-click your project and choose **Trust project** if you trust its files.
Select GitHub Copilot to start a session on this computer.
From a terminal, run `nexus sessions start "Review this project" --agent copilot`.

{{muse_plan}}
