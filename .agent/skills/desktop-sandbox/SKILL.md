---
name: desktop-sandbox
description: Run a Nexus desktop build in a sandbox of its own and test it end to end without the person's mouse, keyboard or app. The Electron app (apps/desktop-next) by default; the GPUI app only when the person asks for it. The sandbox has its own store, settings and engine, a headless screen (Xvfb, or KWin), and the person's Nexus sign-in, device key and agent logins, so nobody signs in again. Agents click and type by role and text, read the accessibility tree, call the app and its engine, and take screenshots; the person can open any sandbox in a window. Use when the user says "test it in a sandbox", "e2e test the app", "spawn a sandbox", "screenshot the app", "check it in the running app", "open your sandbox", "gpui sandbox", or runs /desktop-sandbox [up|down|view|shot|click|call|...] [args]. Linux only.
---

# Desktop sandbox

Use a sandbox to check a desktop change in the real app. Never quit, restart or send input to the person's Nexus.
A sandbox is a second app with its own folders, on a screen of its own. The person's app and desktop stay as they are.

Run the script as `.agent/skills/desktop-sandbox/scripts/nexus-sandbox` from a checkout of this repository. The
examples below call it `nexus-sandbox`.

This page is about the Electron app, which is the default. **Use the GPUI app only when the person asks for it**: then
pass `--shell gpui` and read [references/gpui.md](references/gpui.md) instead of the rest of this page.

## Start one

Build the app once in the checkout you test (`apps/desktop-next`):

```sh
npm ci && npm run get && npm run build      # get: the engine (nexus-host) and the fake server, through `gh`
node node_modules/electron/install.js        # only when npm skipped Electron's own install step
```

Then:

```sh
nexus-sandbox up inbox-e2e --project ~/code/nexus      # this checkout's apps/desktop-next, headless
nexus-sandbox up p4 --app ../other-worktree/apps/desktop-next
nexus-sandbox up rel --app ~/Downloads/Nexus.AppImage    # a packaged build
nexus-sandbox up demo --window                           # in a window the person can use (KWin)
```

`up` answers JSON: the app, the screen, whether it signed in and from which app, the projects it added and the
sandbox's folder. It returns when the window is ready to use, in about two seconds. A name is 1 to 40 of `a-z`, `0-9`
and `-`. Pick one per test, such as the PR or the feature.

- `--app` takes an `apps/desktop-next` folder, built, or a packaged app's program. Default: this checkout's folder.
  A change to the app needs `npm run build` and `restart` before the sandbox shows it.
- Without `--screen`, `up` takes KWin where `kwin_wayland` is installed, else Xvfb. A machine with no desktop, such as
  a Nexus cloud machine, gets Xvfb.
- `--env KEY=VALUE` sets a variable for the app, such as `NEXUS_HOST_BINARY=...` for an engine you built. `restart`
  keeps it.
- `--project` adds a folder as a project, as the app's own button does, and trusts it. Pass `--untrusted` to test
  the trust question.

## What a sandbox takes from the person

| What | From | How |
| --- | --- | --- |
| Nexus sign-in | The Electron app's `vault.json`; else the GPUI app's | One entry, copied 0600 |
| Device key | Beside the sign-in (`<gateway>#e2e-device`) | Copied: Gateway sees the same computer and asks for no new device approval |
| Claude Code, Codex and other agent logins | The person's `~/.claude`, `~/.codex`, ... | Nothing is copied: HOME stays the person's |
| Settings | The app's `desktop.json`, its engine's `settings.json`, the Gateway address | Copied once; a sandbox never takes the global shortcut, never starts at login, skips the first steps |
| Connected Claude plans | `plans.json` (accounts, no token) | Copied once; the tokens: see below |
| The `nexus` CLI's config | `~/.nexus/factory/config.json` | Copied |

It writes none of the person's files. `--no-sign-in` starts signed out and takes none of the above.

**Plan tokens for cloud sessions** are in the system keyring, which the sandbox's own D-Bus cannot reach. Without them
the app says "Your Claude plan isn't connected for the cloud yet"; local sessions do not need them. `--share-keyring`
runs the app on the person's D-Bus session, where it finds them. Then a Disconnect in the sandbox removes the person's
real token, and the app's notifications reach the person's desktop. Use it only to test cloud sessions on a plan.

**Never sign out in a sandbox.** Its token is the person's: a sign-out ends it at Gateway, and the person's own app is
signed out too. `down --purge` only deletes the sandbox's copy.

Sessions in a sandbox run on the person's agent logins and Gateway budget. Their worktrees and `nexus/...` branches
are in the person's real repositories and `~/nexus-electron/worktrees`, and `down --purge` keeps them. Remove the ones
your test made with `git worktree remove` and `git branch -D`.

## Drive it

| Command | What it does |
| --- | --- |
| `tree NAME [--selector CSS]` | The window's accessibility tree, as roles and names |
| `click NAME --role button --label 'New session'` | Click what the tree names; also `--text 'Archived'`, `--selector CSS`, `--exact`, `--nth N`, or `X Y` |
| `type NAME 'text'` | Type into the focused field |
| `keys NAME 'enter ctrl-a shift-tab'` | Press keys; Playwright's names (`Control+A`) work too |
| `open NAME /settings` | Open a view by its address |
| `shot NAME [OUT.png] [--screen]` | Screenshot the window, or the whole screen; prints the path |
| `call NAME tools` | The calls of the engine's core protocol (`docs/CORE-PROTOCOL.md` in the app) |
| `call NAME CALL '{json}' [--cloud]` | One core call to the engine, or to Gateway: `listProjects`, `addProject`, `listSessions`, ... A key for calls that change state is added when missing |
| `app NAME METHOD ['{json}']` | One of the app's own calls (`src/shared/contract`): `host.state`, `local.agents`, `plans.state`, ... |
| `eval NAME 'JS'` | Run JavaScript in the window; prints its value |
| `project NAME PATH [--untrusted]` | Add a folder as a project |
| `logs NAME [-n N]` | The app's log |
| `restart NAME` | Stop and start again with the same store: test what survives a restart |
| `view NAME` / `hide NAME` | Restart in a window on the person's desktop, or headless again |
| `list` | Every sandbox, running or stopped, and its app |
| `down NAME [--purge]` | Stop it, with its engine, agents and MCP servers; `--purge` also deletes its folder and its copy of the sign-in |

Each command attaches to the app through Chromium's debugging port, does one thing and lets go. Many agents can use
one sandbox at once.

## A test, step by step

1. `nexus-sandbox up NAME --project REPO`. Check `signedIn` in its answer.
2. `tree NAME` to see what is on screen, then `click`, `type` and `keys` as a person would. Prefer `--role` and
   `--label` to coordinates: they name what you mean and survive a layout change.
3. Read state with `app NAME host.state`, `call NAME listSessions '{}'` or `tree NAME --selector main`. Poll until the
   state you test appears; a session's answer ends with "Worked for ...".
4. `shot NAME` at each state. Look at each picture before you claim a result.
5. `restart NAME` when the feature must survive one.
6. `down NAME --purge` when done. Leave it up only when the person asked to look, and tell them its name and
   `nexus-sandbox view NAME`.

Screenshots for the person go in `.nexus/artifacts/` of the project: `nexus-sandbox shot NAME .nexus/artifacts/x.png`.

## On a machine with no display

Nothing more is needed than Xvfb: `sudo apt-get install xvfb xauth dbus` (and `imagemagick` for `shot --screen`).
The Electron app draws on the CPU there. A cloud machine has no Nexus sign-in of the person and often no agent login:
start with `--no-sign-in`, or point the sandbox at a fake with `--env NEXUS_URL=...` as the app's own checks do
(`apps/desktop-next/dev/fake`).

## Limits

- Linux only, with `dbus-run-session`, Node.js and the app's `npm ci` (the driver is its `playwright-core`).
- A dev checkout runs Chromium without its sandbox (`--no-sandbox`) unless `chrome-sandbox` is setuid root. A packaged
  app keeps its own.
- The `nexus` CLI's `sessions` commands talk to the GPUI app's outside-access socket, which the Electron app does not
  have. Use `call` and `app` instead.
- An Xvfb screen has no window manager: the window keeps the size it asks for. `--window` and `view` need KWin.
- Sandboxes live in `~/.local/share/nexus-sandboxes` (`NEXUS_SANDBOX_HOME` moves them). Each costs memory: the app,
  its engine and each MCP server an agent starts. Run a few, not dozens, and `down --purge` each one when done.
- Tests: `cd scripts && python3 -m unittest test_nexus_sandbox test_sandbox_screen test_sandbox_electron`.
