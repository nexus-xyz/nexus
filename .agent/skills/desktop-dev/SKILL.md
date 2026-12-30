---
name: desktop-dev
description: The dev build of the Nexus desktop app (Linux and macOS). It is the Electron app (apps/desktop-next). One local build of origin/main plus an include list (PRs, local branches from any worktree, GitHub searches, uncommitted work), merged and built by one queued builder and opened from the "Nexus (dev)" launcher. Many agents add their work in parallel with `desktop-dev include .`; quitting and reopening the app picks up the newest green build. Use when the user says "put this in my app", "include my change", "add PR #N to the dev build", "dev build", "rebuild my app", "what is in my app", or runs /desktop-dev [include|exclude|build|wait|status|rollback|resolve|install] [args].
---

# Nexus dev build

The person's everyday app is the **dev build**: `origin/main` plus an **include list**. The `desktop-dev` script owns
the list, a queued builder and the install. Run it as `desktop-dev` once installed, else as
`.agent/skills/desktop-dev/scripts/desktop-dev`.

## Which app

The dev build is the **Electron app** (`apps/desktop-next`).

- The Electron build is packed as the next version of the installed app (`NEXUS_PLACE=installed`), unsigned. It never
  updates itself.
- On its first start it ends the GPUI app's background service. Then it takes that app's sign-in, settings and
  sessions (apps/desktop-next/docs/ARCHITECTURE.md, "Taking the older app's place"). Tell the person to open it when
  no GPUI agent is at work.
- The builder builds its engine (`nexus-host`) from the merged worktree into `resources/bin`. It runs `npm ci` when
  `package-lock.json` changes.
- An include is relevant when it touches `apps/desktop-next` or a crate of `nexus-host`.
- The builder hashes the engine's crates to report changes. Use `desktop-dev build --new-service` to force a new stamp.

## Install once

From a checkout of this repository: `desktop-dev install`. It records the checkout and its remote (`upstream` in a fork,
else `origin`), puts `desktop-dev` in `~/.local/bin`, and adds the launcher "Nexus (dev)". The launcher opens
`~/.local/share/nexus-desktop-dev/current`, so a pin on the taskbar survives every build. The dev app shares the
official app's data and sign-in. Only one of the two runs at a time: a second launch brings the first forward.

- Linux: the desktop entry opens the installed build with the Electron app's icon.
- macOS: the launcher is `~/Applications/Nexus (dev).app`. It opens the build's `Nexus.app`, which has the official
  app's bundle id. Tell the person to pin the launcher in the Dock, not the running app.

`install` replaces the earlier `gpui-dev` command and removes its `~/.local/bin/gpui-dev` link.

Never edit the app's settings (`~/.config`, or `~/Library/Application Support` on macOS) yourself.

## Put a change in the app

From the worktree that holds the change:

```sh
desktop-dev include .          # this worktree's branch: commit first
desktop-dev include . --wip    # or a snapshot of its uncommitted tracked changes (stage new files first)
desktop-dev wait               # waits for the build; exit 0 = in, 2 = your include was skipped, 1 = the build failed
```

Other refs: `pr:23250` (or `23250`), `pr:23250@<sha>` (pinned), `branch:<name>`,
`search:<GitHub query>` (for example `search:author:@me label:desktop`, run again on each build).
`desktop-dev exclude <ref>` removes one; `exclude .` removes this worktree's branch and its snapshot.

`include` and `exclude` ask for a build and print a ticket. One builder runs at a time. A request during a build
waits, and the next build takes every waiting request. `wait <ticket>` reports on your includes.

Then tell the person what `wait` printed: "Quit and reopen Nexus (dev)." or "Quit and reopen Nexus (dev). Its engine
changed too."
Never quit, restart or send input to the app or its service. The person reopens it.

## Read a result

`desktop-dev status` shows the installed build, the queue and each include's state:

- `in`: merged and built.
- `in main`: already on main. An explicit include leaves the list by itself.
- `not relevant`: changes nothing the app builds from, so it was not merged.
- `conflict`: did not merge. The reason says with what:
  - with main: merge `origin/main` into your branch, then `desktop-dev include .` again;
  - with another include: run `desktop-dev resolve <ref>`. It merges the includes in a scratch worktree and stops at
    the conflict. Fix the files, `git add` them, and run `git -c rerere.enabled=true commit --no-edit` there. Every
    later build reuses that fix. Then `desktop-dev build`.
- `broken`: the build failed with it, and passed without it. Fix your branch, then include it again.
- `skipped`: closed PR, or a ref that does not exist.

A failed build installs nothing: the launcher keeps the last green build. Logs: `~/.local/state/desktop-dev/logs/`.
`desktop-dev rollback` points the launcher at the build before.

## Rules

- Never push, comment on or change a PR. The builder only reads them.
- Never touch the builder's worktree (`~/.local/state/desktop-dev/checkout`) or the install folders by hand.
- Never quit or restart the app or the service, and never send keyboard or mouse input to the desktop.
- Never write the real `~/.config` or `~/Library/Application Support`.
