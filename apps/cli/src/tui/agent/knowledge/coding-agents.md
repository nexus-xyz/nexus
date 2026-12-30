# {{gateway_agents}} through Nexus

`nexus claude` and `nexus codex` start the real Claude Code and Codex. The agents stay as they are.
Read this page when the person asks how to run those agents through Nexus, or about `nexus mcp`.
You are none of them: `overview` lists the agents.

## Two routes

| Route | Where model calls go | Metered and checked by policy |
| --- | --- | --- |
| The person's own plan (the default) | Straight to Anthropic or OpenAI, on their Claude or ChatGPT plan | No. Nexus records the session only |
| Gateway | Through Nexus Gateway | Yes |

```sh
nexus agents                       # what is installed and signed in, each route, and who pays
nexus claude --api                 # this run through Gateway
nexus agents use claude gateway    # always through Gateway
nexus agents setup claude          # how to set the Gateway route up, step by step
```

- Nexus never installs a coding agent. The person installs it.
- On the Gateway route, a call uses the organization's own provider key, or Nexus's provider accounts.
- `nexus agents` shows who pays on each route, and what is left to set up, with the command for each step.
- Owners and admins can turn the plan route off for the organization. Then every run goes through Gateway.
- In Nexus Desktop, open Settings › Agents and plans to connect accounts and check their limits.
- Choose who pays when you pick a model. You can set a default account for each plan.
- **Switch accounts near a limit** lets Claude Code switch accounts at 90% of a limit.
  Codex switches only for new sessions. Choose **Skip when switching** to exclude an account.

## Run

```sh
nexus claude -p "hello"         # arguments go to Claude Code unchanged
nexus codex exec "hello"
nexus claude --team platform    # this session's spend goes to that team
nexus claude --model auto       # Auto: picks on your plan first, or via Gateway with --via gateway
```

- On the plan route, `--model auto` never starts a paid model. When the plan has no room, the launch stops and tells you to run `nexus claude --via gateway --model auto` (or `nexus codex --via gateway --model auto`) or pass `--model <id>`.
- Put an argument after `--` when Nexus would read it: `nexus claude -- --help`.
- Each run opens a session that the person sees in Nexus UI.
- On the Gateway route, a refused model or a spent budget reaches the agent as the provider's own error.
- Both launchers explain pages and connector discovery. Connector tools use Nexus MCP.
- They also write the person's skills into the agent's skills folder. `--no-skills` skips that.
- `nexus agents share latest --org` shares this folder's newest Claude Code session as an artifact. See `chat`.
- Do not start another coding agent from here unless the person asks.

## Agents on the person's own plan only

{{plan_agents}} use their own provider setup. Read `plan-agents`.

## Nexus as tools for another agent

`nexus mcp` is a local MCP server. It gives an agent Nexus as tools, under the person's own sign-in.

```sh
claude mcp add nexus -- nexus mcp
codex mcp add nexus -- nexus mcp
```

- Its tools read spend, budgets, usage, models, teams and agent sessions.
- For owners and admins, its tools also change members, teams, budgets, policies and keys. The agent asks before each change.
- It can publish a page, read or change a connector, and ask the person's assistant.
- Connector writes need a session agent link. Organization and personal settings start on; saved switches and lists take precedence.
- MCP discovery works outside Nexus Desktop, without repository instructions.
- It has no tool that adds a provider key or creates an API key. Those secrets would stay in the transcript.

## Agents in Nexus for desktop

Run agents in separate Code sessions. See `desktop` for projects, tools and permissions.

- If your organization allows session following, turn on **Show team in sidebar** in Settings › Appearance.
  Open **Team sessions** and choose **Follow**. The session appears under **Following** in the sidebar.
  You can see the teammate, agent and running status. Desktop cannot show the encrypted title or conversation.
- To remove a worktree but keep the session, open the session menu and choose **More** › **Remove worktree**.
  Nexus keeps the worktree if removal would lose work.
- The session engine runs your shells. Close a terminal to end its shell.
  In **Commands**, choose **Hide from the agent** to make a command private.
- Each session has its own Browser tabs. If Nexus keeps running when you close the window, the tabs stay open.
  Switching accounts closes the pages.
- In **Agents**, choose **New side chat** to ask a question outside the main conversation.
  Choose **Send to session** to pass the latest answer to the main session after its current work.
  With local saving on, Desktop keeps drafts and their attachments across reloads.
  In a Code session, Desktop attaches text pastes longer than 8,000 characters as `pasted-text.txt`.
