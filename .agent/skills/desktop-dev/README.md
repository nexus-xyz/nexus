# desktop-dev

This skill runs your everyday Nexus desktop app from a local dev build: `main` plus the changes you include.
The dev build is the Electron app (`apps/desktop-next/`).
It is for anyone who works on the app and the crates it uses, and for their agents.
It runs on Linux and macOS (Apple silicon).
It needs `git`, `gh` (signed in), Python 3.11 or later, Rust 1.100, Node 22.12 or later and npm.

## Set it up

```bash
.agent/skills/desktop-dev/scripts/desktop-dev install
desktop-dev include "search:author:@me"   # your open PRs, for example
```

Install adds `desktop-dev` to `~/.local/bin` and the launcher "Nexus (dev)".
The first start of the Electron build takes the GPUI app's sign-in, settings and sessions.
`install` replaces the earlier `gpui-dev` command and removes its link.

In a fork, add this repository as the `upstream` remote before you install.
The builder then takes `main` and the PRs from it, as `gh` does.

The new command uses its own state folder. Add your includes again if you used `gpui-dev`.
If you installed `desktop-dev` from another checkout before, install removes that checkout's builder worktrees.
It also renames the old include list to `includes.toml.old`, because its PRs and branches name the other repository.

On macOS, the launcher is `~/Applications/Nexus (dev).app`.
It opens the newest build's `Nexus.app`, signed ad hoc.
To keep it in the Dock, drag the launcher there, not the running app: the running app's path changes with each build.
Quit the installed Nexus before you open Nexus (dev). Both have the same bundle id, so macOS brings the running one
forward.
On macOS's own `/usr/bin/python3` (3.9), install Homebrew's `python3` first.

Agents load the skill from this repository: Claude Code through `.claude/skills/` and Codex through `.agents/skills/`.
Both are links to `.agent/skills/`. No other link is needed.

## Use it

- An agent runs `desktop-dev include .` in its worktree, then `desktop-dev wait`. No push is needed.
- Many agents can include at once. One builder runs at a time, and each build takes every waiting request.
- When a build is ready, a desktop notification says so. Quit and reopen Nexus (dev).
- `desktop-dev status` lists the includes and their states, and `desktop-dev rollback` goes back one build.

`SKILL.md` has the details: include kinds, conflicts and broken builds.

## Where things are

- `~/.local/state/desktop-dev/`: the include list (`includes.toml`), the builder's worktree (`checkout/`), the last
  result (`last.json`) and the logs.
- `~/.local/share/nexus-desktop-dev/`: the builds (`builds/<n>/`, each with `DEV-BUILD.json`, and on macOS
  `Nexus.app`) and `current`.
- `scripts/`: the command (`desktop-dev`) and its modules. Test them with
  `python3 -I -m unittest discover -s .agent/skills/desktop-dev/scripts`.
