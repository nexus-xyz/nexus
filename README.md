<p align="center">
  <a href="https://nexus.inc">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/logo-dark.svg">
      <img src="docs/assets/readme/logo-light.svg" width="280" alt="Nexus">
    </picture>
  </a>
</p>

<p align="center"><strong>The open-source coding agent for ambitious teams.</strong></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/hero-dark.png">
    <img src="docs/assets/readme/hero-light.png" width="830" alt="The Nexus desktop app: the sidebar with sessions grouped by project, a Claude Code session that fixed a flaky checkout test, and the side pane with the changes.">
  </picture>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-111113?style=flat-square" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/macOS%20%7C%20Linux%20%7C%20Windows-111113?style=flat-square" alt="Runs on macOS, Linux and Windows">
  <a href="https://github.com/nexus-xyz/nexus/stargazers"><img src="https://img.shields.io/github/stars/nexus-xyz/nexus?style=flat-square&color=111113" alt="GitHub stars"></a>
</p>

<h3 align="center">
  <a href="https://nexus.inc/download">Download</a> &nbsp;·&nbsp;
  <a href="https://nexus.inc">Website</a> &nbsp;·&nbsp;
  <a href="https://nexus.inc/docs">Docs</a> &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contribute</a> &nbsp;·&nbsp;
  <a href="https://github.com/nexus-xyz/nexus/discussions">Discussions</a> &nbsp;·&nbsp;
  <a href="https://x.com/nexusinc">X</a>
</h3>

Nexus is one place for all your coding agents. Run Claude Code, Codex, Grok, OpenCode, Antigravity, Muse Code and Mistral Vibe side by side.
Run agents unmodified on your computer. Claude Code, Codex, OpenCode and Nexus's own agent also run on cloud machines.
Mistral Vibe runs on your computer only.
Every session gets a workbench with a browser, a terminal, files and changes.
You can follow and answer synced sessions from your phone.

This repository holds the desktop app for macOS, Linux and Windows, the `nexus` command line, and the phone app.
The desktop app is built with Electron. Its sessions run in a separate Rust service, so they go on when a window closes.

<!--
  Demo video goes here: a short GIF or MP4 of one session from prompt to merged pull request.
  Put the file under docs/assets/readme/ and embed it with a relative path.
-->

## Install

You need a Nexus account to use the app. If you have none, the first sign-in in your browser creates it.

**Desktop app.** Download a package for your platform from the [download page](https://nexus.inc/download),
or install it with one command.

On macOS or Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop/packaging/install/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop/packaging/install/install.ps1 | iex
```

The command installs the latest stable release and checks its SHA-256. Run it again to update.

**Command line.** Install the `nexus` command on macOS or Linux:

```sh
curl -fsSL https://nexus.inc/install.sh | bash
```

On Windows, in PowerShell:

```powershell
irm https://api.nexus.inc/install.ps1 | iex
```

**Phone.** [The mobile app](#the-mobile-app) is in `apps/mobile`, and you can build it from this repository.

The app talks to the Nexus Gateway through the `nexus-client` crate.
Point it at another Gateway with the `NEXUS_URL` environment variable.

## Features

<table>
<tr>
<td width="50%" valign="top">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/agents-dark.png">
    <img src="docs/assets/readme/agents-light.png" width="100%" alt="The model picker: your Claude and ChatGPT accounts, the models of the chosen one, and how hard it thinks.">
  </picture>
  <h3>Every agent, one place</h3>
  <p>Run Claude Code, Codex, Grok, OpenCode, Antigravity, Muse Code and Mistral Vibe in parallel sessions. Pick the agent and model per session. Pay with your own plan or your team's budget, where the agent supports it.</p>
</td>
<td width="50%" valign="top">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/workbench-dark.png">
    <img src="docs/assets/readme/workbench-light.png" width="100%" alt="The Changes tab beside a session, with the diff of each file.">
  </picture>
  <h3>A workbench beside every session</h3>
  <p>Check the agent's work without leaving the conversation: a browser, terminals, files and changes, and the session's GitHub pull request with its checks, reviews and review threads.</p>
</td>
</tr>
<tr>
<td width="50%" valign="top">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/sessions-dark.png">
    <img src="docs/assets/readme/sessions-light.png" width="100%" alt="The sidebar with bots, and with projects that each list their sessions.">
  </picture>
  <h3>Sessions grouped by project</h3>
  <p>Every session lives under its project, so you can see at a glance what each agent is working on and pick up where you left off.</p>
</td>
<td width="50%" valign="top">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/anywhere-dark.png">
    <img src="docs/assets/readme/anywhere-light.png" width="100%" alt="The menu that picks where a session runs: this computer, a cloud machine, a new worktree or the project folder.">
  </picture>
  <h3>On your computer or in the cloud</h3>
  <p>Run a session on this computer, with your files and tools, or on a cloud machine that keeps working when your laptop sleeps.</p>
</td>
</tr>
</table>

**Also in the box:**

- **[Share secrets with coding agents](docs/guides/secrets.md).** Provide a credential outside chat and revoke access to its file.
- **Follow from your phone.** The phone app lists the same sessions as the desktop, so you can answer an agent or allow a command from anywhere.
- **Sign in once.** A browser-approved device flow, with the token kept in the operating system's credential store.
- **Ask without a project.** Open a session with no project to ask a question or think something through. Pick a model, or leave it on Auto.
- **Always one shortcut away.** The app lives in the tray or menu bar, and opens a small ask window from a global shortcut.
- **Open source.** The desktop app, the command line and the mobile app are MIT licensed.

## How it works

The desktop app is in `apps/desktop-next`. Its page is a React app that also runs in a browser.
Sessions on your computer run in `nexus-host`, a Rust service that goes on when the window closes.
The app and the service speak one protocol, and cloud machines run the same service.
Session logic is in the `nexus-workbench` crate. Calls to the Gateway from Rust go through `nexus-client`.
[ARCHITECTURE.md](ARCHITECTURE.md) maps the repository.
The app's own [guide](apps/desktop-next/docs/ARCHITECTURE.md) says how it is built.

| Path | What it is |
| --- | --- |
| `apps/desktop-next` | Nexus Desktop, on Electron. Its [README](apps/desktop-next/README.md) says how to run it. |
| `apps/desktop` | The desktop app before it, on GPUI. It updates to the Electron app. |
| `apps/cli` | The `nexus` CLI. See [The `nexus` CLI](#the-nexus-cli). |
| `apps/mobile` | The phone app. See [The mobile app](#the-mobile-app). |
| `packages/kit` | `@nexus/kit`, the TypeScript kit the phone app uses. |
| `crates/` | The shared Rust crates. See [Crates](#crates). |
| `vendor/` | Patched copies of GPUI's crates, `global-hotkey` and `alacritty_terminal`. See [vendor/README.md](vendor/README.md). |

## Build from source

To run the desktop app, follow [its start guide](apps/desktop-next/docs/START.md). It needs Node, and no Rust.
The rest of this section builds the GPUI app that came before it.

You need Rust 1.100, installed with [rustup](https://rustup.rs). `rust-toolchain.toml` pins it, so rustup installs it
the first time you run `cargo` in the repository.

Then install the system packages for your platform.

| Platform | What to install |
| --- | --- |
| macOS | Xcode command line tools (`xcode-select --install`), then `brew install cmake ninja` |
| Linux (Debian, Ubuntu) | `sudo apt install build-essential clang cmake libfontconfig-dev libfreetype-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libvulkan1 ninja-build libasound2-dev libgtk-3-dev libayatana-appindicator3-dev` |
| Linux (Arch) | `sudo pacman -S base-devel clang cmake fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 libxcb vulkan-icd-loader ninja alsa-lib gtk3 libayatana-appindicator`, plus your GPU's Vulkan driver |
| Windows | Microsoft C++ Build Tools ("Desktop development with C++") and Ninja |

Build and run from the repository root:

```sh
cargo run -p nexus-desktop-gpui --locked --release
```

The first build takes several minutes. Use the committed `Cargo.lock`.
A debug build of GPUI is much slower, so use `--release` to judge how the app feels.

For a faster edit loop, use the `fast` profile:

```sh
cargo run -p nexus-desktop-gpui --locked --profile fast
```

Two optional settings save time when you build more than once:

- `CEF_PATH=$HOME/.cache/nexus-cef` shares one download of the embedded browser (CEF) between checkouts.
- `NEXUS_BUILD_SHA=local` stops each commit from rebuilding the app for its version string.

### Stand-in logos

Some logos are not in this repository, because they are not cleared for open-source use.
The repository's `.cargo/config.toml` sets `NEXUS_HELD_STAND_INS=1`, so `build.rs` draws a plain stand-in for each
missing logo. A build from source therefore shows stand-ins where an official package shows those logos.
The tests that check a real logo's drawing skip in such a build.

### Prebuilt rich-text renderer

`apps/desktop/rich-text/assets/renderer.js` and `renderer.css` are prebuilt files. The app loads them in its
embedded browser to draw rich Markdown, with math and diagrams. Their source is not published yet. We plan to
publish it later.
The third-party packages in the bundle, and their licenses, are listed in `renderer.js.packages.json` beside them.

## The `nexus` CLI

`apps/cli` is the `nexus` command-line tool. It signs in to Nexus, asks models questions, starts coding agents
(`nexus claude`, `nexus codex`), manages a team's settings, and runs the Nexus MCP server (`nexus mcp`).
It needs the same Rust toolchain as the app, but not the app's system packages.

Build and run it from the repository root:

```sh
cargo run -p nexus-cli --locked -- help
```

Build it on its own, with `-p nexus-cli`, not with `--workspace`. The desktop app turns on features of shared crates
that the CLI leaves off, so a workspace build gives a different CLI.

## Crates

The crates in `crates/` are shared by the app and the CLI. Five are meant for crates.io (`publish = ["crates-io"]`).
None is published there yet.

| Crate | What it is |
| --- | --- |
| [`nexus-client`](crates/nexus-client) | The client core for the Nexus API: HTTP, sign-in, config, streaming. |
| [`nexus-agents`](crates/nexus-agents) | The coding agents Nexus launches, and the facts about each one. |
| [`nexus-providers`](crates/nexus-providers) | How a coding agent's session is reached and paid. Plain values, no I/O. |
| [`nexus-local-agents`](crates/nexus-local-agents) | What this machine has of each coding agent: binary, version, sign-in. |
| [`nexus-agent-memory`](crates/nexus-agent-memory) | Local memory notes that coding agents share. |

The other crates (`nexus-workbench`, `nexus-host`, `nexus-remote` and the `nexus-desktop-*` crates, among others) are
internal to this repository and are not published. Each of the five has a README with a short example.

## The mobile app

`apps/mobile` is Nexus for iPhone and Android: an Expo (React Native) app on the same Gateway, through the TypeScript
kit in `packages/kit`. [apps/mobile/README.md](apps/mobile/README.md) describes it.

```sh
cd apps/mobile
npm ci
npx expo run:ios       # needs Xcode; or run:android with Android Studio
```

The store accounts, the Nexus icon and Nexus's own hosts are not in this repository. `app.config.ts` reads the
accounts and hosts from the environment (`NEXUS_MOBILE_*`), so a build from here runs under your own, with Expo's
default icon.

The kit's and the app's tests run at the repository root:

```sh
npm ci
npm test                                 # vitest: packages/kit and apps/mobile
npm run typecheck:kit
(cd apps/mobile && npm run typecheck)
```

Nexus's store builds come from a run by hand on `main` (`.github/workflows/mobile-release.yml`), which makes the
`mobile-v*` tag. Anyone with write access starts one (`apps/mobile/README.md`, "Releases").

### The kit as a dependency

Other repositories depend on `@nexus/kit` at a fixed commit of this repository. Each push to `main` that changes
`packages/kit` publishes the release `kit-<commit sha>`, with `npm pack` of the kit as its asset `nexus-kit.tgz`
(`.github/workflows/kit-release.yml`). A repository pins it in its `package.json` and lets its lockfile record the
asset's integrity:

```json
"@nexus/kit": "https://github.com/nexus-xyz/nexus/releases/download/kit-<commit sha>/nexus-kit.tgz"
```

To bump a pin, change the sha to a newer `kit-*` release and run `npm install`.
GitHub marks each `kit-*` release as a prerelease, which sets it apart from the apps on the Releases tab. The download URL is the same.

## Contributing

We welcome bug reports, fixes and features. Anyone may open a pull request.
Only members of Nexus (the [nexus-xyz](https://github.com/nexus-xyz) organization on GitHub) merge them.
Read [CONTRIBUTING.md](CONTRIBUTING.md) first.
All participants follow the [Code of Conduct](CODE_OF_CONDUCT.md).
For help, see [SUPPORT.md](SUPPORT.md). To find release notes, see [CHANGELOG.md](CHANGELOG.md). [RELEASING.md](RELEASING.md) says how each artifact is released.
To report a security problem, follow [SECURITY.md](SECURITY.md).
What the app sends over the network, and how to turn usage data off, is in [PRIVACY.md](PRIVACY.md).
Project decisions are described in [GOVERNANCE.md](GOVERNANCE.md).

## License

Nexus Desktop, the command line and the mobile app are licensed under the [MIT license](LICENSE).
Third-party code keeps its own license. Its notices are in [NOTICE](NOTICE).
The Nexus name and logo are not covered by that license. See [TRADEMARKS.md](TRADEMARKS.md).
The screenshots in `docs/assets/readme/` use demo data. Where they show other companies' agent logos, it is only to
name the agents the app runs. Those logos belong to their owners.
