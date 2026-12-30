# Architecture

This file is a map of the repository for a new contributor.
It says what each part does, how the parts talk and where to look first.
It stays short on purpose. Follow its links for detail.
See the [desktop architecture](apps/desktop-next/docs/ARCHITECTURE.md) for the app people install today.
For where code goes and how to test it, read [docs/guides/contributing.md](docs/guides/contributing.md).

## What this repository ships

- Nexus Desktop for macOS, Linux and Windows (`apps/desktop-next`). Its Electron page also runs in a browser.
  The app pins the version of `nexus-host` that runs local sessions.
- The `nexus` command line (`apps/cli`, the crate `nexus-cli`).
- The phone app for iPhone and Android (`apps/mobile`), an Expo app.
- `nexus-host`, the engine that runs Code sessions and serves them over the core protocol (`crates/nexus-host`).
- `@nexus/kit`, the TypeScript Gateway client that the phone app and the desktop page use (`packages/kit`).

Every client talks to Nexus Gateway. Gateway is not in this repository.
The Gateway serves its [HTTP contract](https://api.nexus.inc/v1/openapi.json) and the core protocol is [docs/protocol/README.md](docs/protocol/README.md).

## How the pieces talk

```mermaid
flowchart LR
  desktop["Nexus Desktop<br/>apps/desktop-next"] --> hostproc["host process<br/>token and sockets"]
  hostproc --> engine["nexus-host<br/>local engine"]
  hostproc --> gateway[("Nexus Gateway")]
  engine --> workbench["nexus-workbench"]
  workbench --> agents["agent processes<br/>Claude Code, Codex"]
  cli["nexus CLI<br/>apps/cli"] --> client["nexus-client"]
  client --> gateway
  remote["nexus-remote"] -- "SSH tunnel or Gateway relay" --> host["nexus-host<br/>on a server"]
  host --> workbench2["nexus-workbench"]
  phone["phone app<br/>apps/mobile"] --> kit["@nexus/kit<br/>packages/kit"]
  kit --> gateway
```

- **Desktop to Gateway.** The sandboxed page talks only to the host process, over IPC.
  The host owns the token and every socket. It connects to `nexus-host` on this computer and to Gateway.
  The page speaks the core protocol through the copy in `apps/desktop-next/src/shared/nexus-kit`.
  Its HTTP calls outside the core protocol go through `apps/desktop-next/src/shared/rest`.
- **Desktop to the local engine.** `nexus-host` runs Code sessions on this computer and owns the session store.
  Only one process owns the store at a time, through a lock file (`crates/nexus-workbench/src/owner.rs`).
  The others read the store.
- **Code sessions on a server.** `nexus-remote` installs `nexus-host` over SSH and talks to it over a WebSocket.
  The host runs the same `nexus-workbench` with no window (`crates/nexus-host/src/lib.rs`).
  A cloud machine's host is reached through Gateway instead (`crates/nexus-remote/src/relay.rs`).
  Gateway makes a machine for a session's start; `nexus-cloud` wakes and sleeps it.
- **[Secrets for coding agents](docs/guides/secrets.md).** Desktop collects consent for one run.
  The local engine or remote `nexus-host` owns the file and its timer through `nexus-workbench`.
  File permissions alone cannot isolate processes that share an operating system account.
  Reconnecting Desktop preserves a running service's grants. Restarting the agent creates a new run outside the original consent.
  The agent must ask again.
- **Web pages and the Browser.** Nexus Desktop draws shared pages in artifacts and a Browser in its own `WebContentsView`.
  The page only reports a rect. Main lays the view over it.
  An agent's browser tools go from the host to main, never through the page.
- **The CLI.** `nexus-cli` uses `nexus-client`, with its blocking client.
  `nexus sessions` reads cloud sessions with `nexus-protocol-client`, and over REST when Gateway has no core protocol.
  With no desktop app on the computer, it runs the sessions engine itself (`apps/cli/src/sessions_engine.rs`).
  It discovers product commands from Gateway at run time (`apps/cli/src/lib.rs`).
- **The phone app.** Every Gateway call goes through `@nexus/kit`.
  The kit is not an npm dependency: `apps/mobile/tsconfig.json` maps the import.

## Map of the repository

### Top-level folders

| Folder | What it holds |
| --- | --- |
| `apps/desktop-next` | Nexus Desktop (Electron, React) and its page in a browser. Read its [README](apps/desktop-next/README.md) and [ARCHITECTURE.md](apps/desktop-next/docs/ARCHITECTURE.md). |
| `apps/cli` | The `nexus` command line, one Rust binary. |
| `apps/mobile` | The phone app (Expo, React Native). Its [README](apps/mobile/README.md) describes it. |
| `crates` | The shared Rust crates. The next section lists them. |
| `packages/kit` | `@nexus/kit`: the typed Gateway client, the core protocol's client and session store, and shared types in TypeScript. |
| `plugins` | A plugin template and an example plugin. A plugin is one MCP server with a manifest. |
| `docs` | The OpenAPI contract, the plugin docs and the guides. |
| `build` | `build/version.rs`, the version string that build scripts share. |
| `tools/eas-cli` | The pinned `eas-cli` that the iOS release job installs (`.github/workflows/mobile-release.yml`). |
| `.github` | CI workflows, the leak gate, scripts and the issue and pull request templates. |

### Rust crates

The root `Cargo.toml` is one workspace: `apps/cli` and `crates/*`.
Each line names the crate's job and the workspace crates it depends on.

| Crate | Job | Depends on |
| --- | --- | --- |
| `nexus-task` | Starts tokio tasks boxed, so tokio's task machinery compiles once per output type. | none |
| `nexus-agents` | The coding agents Nexus launches, as one closed `Agent` enum. No I/O. | none |
| `nexus-providers` | How an agent's session is reached and paid: plain values, no I/O. | `nexus-agents` |
| `nexus-credentials` | Credential names and delivery rules for cloud machines and Desktop. | none |
| `nexus-agent-memory` | Local coding-agent memory, shared by the desktop engine and the CLI. | none |
| `nexus-local-agents` | Which agents this machine has installed, their versions and their sign-ins. | `nexus-task`, `nexus-credentials`, `nexus-agents`, `nexus-providers`, `nexus-agent-memory` |
| `nexus-importers` | Finds Claude Code, Cursor and Codex setups on this computer and maps them to Nexus. | none |
| `nexus-process-tree` | Finds and ends what an agent run left behind. | none |
| `nexus-resources` | What Desktop, its agents and their tools use of this computer: a sampler, a log and a report. | none |
| `nexus-client-core` | The portable Gateway client: paths, answer types, errors, the chat stream, the transport trait. Builds for WebAssembly. | none |
| `nexus-client` | The Gateway client: HTTP (async and blocking), device sign-in, the config file, streaming chat. | `nexus-client-core`, `nexus-task`, `nexus-credentials`, `nexus-agents`, `nexus-local-agents`, `nexus-providers` |
| `nexus-keyring` | keyring 4.2's `Entry` API on the OS credential stores, with the Secret Service store on zbus 6. Callers name it `keyring`. | none |
| `nexus-desktop-values` | Plain Desktop values shared with the page: chat width, panel motion, the title bar's double click. Builds for WebAssembly. | `nexus-client-core` |
| `nexus-desktop-core` | Desktop settings, managed policy, keychain secrets and the device key. No UI toolkit. | `nexus-assistant`, `nexus-client-core`, `nexus-task`, `nexus-client`, `nexus-credentials`, `nexus-local-agents`, `nexus-workbench`, `nexus-providers`, `nexus-remote`, `nexus-desktop-values`, `nexus-keyring` |
| `nexus-desktop-updates` | The updater coordinator: reads a channel's feed and checks signatures. | `nexus-task` |
| `nexus-workbench` | Runs Claude Code and Codex sessions as child processes and keeps their event logs. | `nexus-task`, `nexus-importers`, `nexus-credentials`, `nexus-client`, `nexus-link`, `nexus-agent-memory`, `nexus-local-agents`, `nexus-agents`, `nexus-providers`, `nexus-session-types`, `nexus-protocol`, `nexus-process-tree`, `nexus-resources` |
| `nexus-link` | The end-to-end encrypted phone-to-computer device link, its framing and transports. | `nexus-task` |
| `nexus-remote` | The desktop side of a remote machine: installs and reaches `nexus-host` over SSH. | `nexus-task`, `nexus-workbench`, `nexus-desktop-updates` |
| `nexus-cloud` | Cloud machines: a provider client and the link that wakes a machine and reaches its host. | `nexus-task`, `nexus-credentials`, `nexus-remote`, `nexus-workbench`, `nexus-client`, `nexus-desktop-core` |
| `nexus-pull-requests` | Pull requests through `gh` and `glab`, and the watch that reports changes. | `nexus-desktop-core`, `nexus-workbench`, `nexus-remote` |
| `nexus-host` | The headless workbench for a server and for local sessions. Also a binary. | `nexus-task`, `nexus-credentials`, `nexus-client`, `nexus-agent-memory`, `nexus-workbench`, `nexus-protocol`, `nexus-desktop-core`, `nexus-process-tree`, `nexus-session-types`, `nexus-pull-requests`, `nexus-remote` |
| `nexus-theme-rules` | The colour theme and layout rules every app shares. The kit has a TypeScript port; both run `packages/kit/fixtures/theme-rules`. No UI, no I/O. | none |
| `nexus-cron` | A bot schedule's five-field cron line in an IANA time zone: read it, say it in words, list its next runs. No I/O. The workbench reads lines through its host, so the CLI does not link it. | none |
| `nexus-protocol` | The core protocol's wire types, and the `protocol.json` schema made from them. No I/O; builds for wasm. | `nexus-session-types` |
| `nexus-protocol-fake` | An in-memory protocol server with a fake clock, for tests. It plays the conformance scenarios. | `nexus-protocol`, `nexus-session-types` |
| `nexus-protocol-client` | The core protocol's client: calls, subscriptions, reconnects. tokio natively; the browser's WebSocket on wasm. | `nexus-protocol` |
| `nexus-session-store` | One session as an app holds it, built from what `watchSession` pushes. No I/O, no UI toolkit; builds for wasm. | `nexus-protocol`, `nexus-session-types` |
| `nexus-session-types` | Code session data: the workbench's events, summaries and the types they name. No I/O. | `nexus-agents`, `nexus-providers` |
| `nexus-view-models` | What the apps show, from the protocol's rows: grouping, order, labels, marks and streamed replies, with fixtures for other languages. No UI, no I/O; builds for wasm. | `nexus-protocol`, `nexus-session-store`, `nexus-session-types` |
| `nexus-assistant` | The Assistant's rules and its conversation's state: the agent API's paths, bodies, answers and words. No UI, no I/O; builds for wasm. | `nexus-client-core`, `nexus-session-types` |
| `nexus-cli` (`apps/cli`) | The `nexus` binary. | `nexus-credentials`, `nexus-client`, `nexus-protocol`, `nexus-protocol-client`, `nexus-task`, `nexus-agent-memory`, `nexus-workbench`, `nexus-host`, `nexus-remote` |

To print the current graph, run `cargo metadata --no-deps --format-version 1` and read each package's `dependencies`.

## Invariants

These rules hold today. Each one names where it is enforced or written.

- **A Gateway path is named once, in `nexus-client`.** Its modules hold each `/v1/` path as a constant or a function.
  An example is `crates/nexus-client/src/audit.rs`.
- **The page never holds a token or a socket.** The host process adds the token to the core protocol's hello.
  `services/platform` is the page's only door to the outside.
- **The session engine stays inside its size limits.** `.github/scripts/architecture_check.py` counts the fields of
  `LiveState` and `Inner`, the files with an `impl Workbench` block, and the lines of `crates/nexus-workbench/src/lib.rs`.
  The counts may only go down. CI runs the `ratchet` check.
- **Shared crates start processes through `nexus_workbench::process`.** `crates/clippy.toml` forbids `Command::new`, so no console window opens on Windows.
- **Shared crates start tasks through `nexus_task`.** `crates/clippy.toml` forbids `tokio::spawn` and its variants.
- **`nexus-client` prints nothing.** Callers decide what a person sees (`crates/nexus-client/src/lib.rs`).
- **`nexus-agents` and `nexus-providers` do no I/O.** Their `lib.rs` docs say so.
- **One process owns the Code session store.** It holds the store's lock (`crates/nexus-workbench/src/owner.rs`).
- **The store layout changes in numbered steps.** Add a step to `crates/nexus-workbench/src/store/layout.rs`.
- **Dependencies are pinned to exact versions** (`=x.y.z`) in the root `Cargo.toml`. Builds use `--locked`.
- **No secrets or internal references in the tree.** `.github/workflows/leak-gate.yml` scans every pull request.

## Where tests live

- Rust unit tests sit next to the code: an inline `mod tests`, a sibling `*_tests.rs` or a `tests.rs`.
- Crate integration tests sit in `crates/<crate>/tests/`, such as `crates/nexus-client/tests/`.
- The CLI's integration tests are one binary, `apps/cli/tests/it.rs`. A new test file needs a `mod` line there.
- Stand-in agents for tests are binaries in `crates/nexus-workbench/src/bin/`, such as `fake-claude.rs`.
- Electron app tests are `*.test.ts` files beside the source in `apps/desktop-next/src`. `apps/desktop-next` has its own guide.
- TypeScript tests are `*.test.ts` files beside the source in `packages/kit/src` and `apps/mobile`. `vitest.config.ts` at the root runs them.
- Plugin tests are in each plugin's `test/` folder. No CI workflow runs them.

## CI and releases

Pull request checks, one workflow each:

| Workflow | Checks |
| --- | --- |
| `.github/workflows/crates.yml` | The shared crates: format, clippy, tests, cargo-deny. |
| `.github/workflows/desktop.yml` | The desktop crates on Linux, macOS and Windows, and the Electron app. The required check is `desktop (all systems)`. |
| `.github/workflows/cli.yml` | The CLI: clippy and tests. |
| `.github/workflows/mobile.yml` | The kit and the phone app: typecheck, vitest, an Android debug build. |
| `.github/workflows/architecture.yml` | The session engine ratchet. Its required check is `ratchet`. |
| `.github/workflows/leak-gate.yml` | Secrets and internal references. |

Releases start from a run by hand on `main` or from pushes to `main`. Each workflow's header comment explains its process.

| What | Trigger | Workflow |
| --- | --- | --- |
| Nexus Desktop and `nexus-host` | a run by hand on `main`, with dry run, beta and stable | `.github/workflows/desktop-next-release.yml` |
| Published desktop files and switch of the older GPUI app | called by `desktop-next-release.yml` | `.github/workflows/release.yml` |
| `nexus` CLI | a run by hand on `main`, which makes the `cli-v*` tag | `.github/workflows/cli-release.yml` |
| Phone app | a run by hand on `main`, which makes the `mobile-v*` tag | `.github/workflows/mobile-release.yml` |
| `@nexus/kit` tarball | a push to `main` that changes `packages/kit` | `.github/workflows/kit-release.yml` |

The desktop release design and steps are in [apps/desktop-next/docs/RELEASE.md](apps/desktop-next/docs/RELEASE.md).
The CLI reads the root `VERSION` file. The host reads `crates/nexus-host/VERSION`.
Both add the Git commit ID through `build/version.rs`.
