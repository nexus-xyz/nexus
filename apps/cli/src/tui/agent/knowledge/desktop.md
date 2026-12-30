# Nexus for desktop and its Code sessions

Nexus Desktop runs on macOS, Windows and Linux. Read this before you use its Code sessions or tools.

With automatic updates on, Desktop checks shortly after startup and every four hours.
Local agents can keep working during a restart.
If you stop them for an update, **Continue your agents** lets you resume one or all of them.

## Sessions, projects and worktrees

- Open a folder as a project or clone a repository. Choose **Project folder** or **New worktree** for a session.
- When you switch agents, check **Billed to**. The next agent gets the request, recent messages, commands and changed file names.
- The model picker shows **Effort** and **Fast mode** when available. Fast mode costs more.
- **Move to a new worktree** moves uncommitted changes to a new branch.
- In Settings › Projects, **Worktree cleanup** can remove worktrees after a merge.
  It keeps the branch and skips worktrees if removal would lose work.
- Permission modes set approvals. Your modes follow `agent`.
- **Ask again** resends the message with its attachments. If any are missing, write a new message and attach them again.

## The side pane

| Tab | What the person sees |
| --- | --- |
| Changes | Changes for the session, a turn or the branch, and uncommitted changes |
| Files | Session files, search and previews |
| Browser | Up to 20 tabs for websites and local servers |
| Agents | Subagents, subsessions and side chats |
| Commands | Active and background commands, command history and terminal output |
| Artifacts | Shared sessions, pages, versions and sharing controls when signed in |

- The side pane can follow the agent to a file, page or tool. Choose **Resume following** to catch up.
- Add a screenshot, element or console message to your next message from Browser.
- Move Files, Commands or Browser to a separate window and back.
- Open a local file in your editor with **Open in editor**.
- Use **New terminal** to open a shell in the terminal panel. You can split the panel.

## What the app shows from your work

- Start a web app's local server and keep it running. Give its full address, like `http://localhost:5173`.
- Select a page card in the conversation to open the page in Artifacts.
- Link images and videos under `.nexus/artifacts/` to show them in Artifacts: `![Login page](.nexus/artifacts/login.png)`.
- Before saving the first file, add `.nexus/artifacts/` to the file named by `git rev-parse --git-path info/exclude`. Leave `.gitignore` unchanged.
- This folder holds UI previews. Nexus Artifacts are shared chats and pages.
- Without browser tools, use the workspace's browser tests or ask the person for a screenshot from Browser.

## The app's tools

Check your prompt for the MCP servers and tools available in this session. Use only the tools it lists.

| Server | Tools |
| --- | --- |
| `nexus_app` | Subsessions, schedules and terminal commands |
| `nexus_browser` | Browser controls such as `browser_open`, `browser_read`, `browser_click` and `browser_screenshot` |
| `nexus` | Nexus tools such as `createPage` and `writePageVersion` |

- Full tool names use `mcp__<server>__<tool>`, for example `mcp__nexus_app__terminal_run`.
- Use `terminal_run` for a server that must keep running.
- Configure other servers in Settings › MCP servers.

## Subsessions

A subsession is a session its parent started, in its own worktree; in a multi-repo folder, pass `repo`.

- `start_session` starts one, `inbox_send` messages one. Then end your turn: results arrive as messages.
- `wait_sessions`: a short check, 60 seconds at most. `subscribe_session`: a child's next result.
- `list_sessions`: yours, with status and limits. `list_projects`: where you can start one.
- `stop_session` pauses one, `archive_session` cleans one up. `handoff_session` replaces this session, only when asked.
- `schedule_session`, `list_schedules`, `cancel_schedule`: schedules. A subsession sends its parent news with `report_to_parent`.
- To change one session, open its menu and choose **More** › **Allow subsessions**. If off, work here.
- In Settings › Agents and plans › Subsessions, choose where subsessions run and which agents can run them.
  **Use other projects** allows only open, trusted projects.
- Start sessions another way only if asked. Before you start, stop, archive or hand off a session, read `desktop-sessions`.

## The nexus CLI inside a session

- Your model calls use the app's sign-in. A `nexus` command you run in the shell does not.
- The shell CLI has its own saved sign-in. It can be another Gateway or organization, or signed out.
- Reading with it is fine. Say which sign-in answered when it matters.
- Before a command that publishes or changes something, run `nexus auth status`. Tell the person which organization it acts in, and go on only if they agree.
- With no page tools, publish a page that way: write the file, check the sign-in, ask, then `nexus pages publish`.

## Schedules

- Manage schedules in Settings › Schedules. Each run starts a session with the saved message and project.
- Set an interval, choose days and a time, or choose **Manually** for **Run now** or a webhook.
- A schedule never runs above the permission mode of the agent that added it.

## From outside the app

See `desktop-sessions` to use Code sessions from outside the app.

## Screen recordings

On macOS, `nexus recordings` lists existing screen recordings. Run `nexus recordings show latest` to read the newest summary.
