# Contributor guide

This guide is for people who change code in this repository.
It says where code goes, how state moves in the desktop app, how to test each part and how to debug.
Read [ARCHITECTURE.md](../../ARCHITECTURE.md) first for the map.
[CONTRIBUTING.md](../../CONTRIBUTING.md) covers setup, the pull request process and the sign-off.
For the Electron app's own rules and commands, read
[apps/desktop-next/docs/CONTRIBUTING.md](../../apps/desktop-next/docs/CONTRIBUTING.md) and
[apps/desktop-next/docs/ARCHITECTURE.md](../../apps/desktop-next/docs/ARCHITECTURE.md).

## Where code goes

### A desktop view or feature

Give each feature its own folder in `apps/desktop-next/src/renderer/src/features/<name>/`.
Its `register.ts` adds tools, commands, routes, menu items, slots and overlays to the registry.
Its `settingsPages.ts` adds pages to Settings. Nothing lists features in a shared file.

- **A page of settings.** Use `defineSettingsSection` in the feature's `settingsPages.ts`.
  Follow the parts and rules in [apps/desktop-next/docs/CONTRIBUTING.md](../../apps/desktop-next/docs/CONTRIBUTING.md).
- **A side-pane tool.** Use `defineTool` in `register.ts` and load its component with `part(() => import(...))`.
- **Feature state.** Keep state in `src/renderer/src/models/`, in a store with one owner.
  Use `kept(name)` for what this device keeps for a person, `scopedStore` for a person's app state and
  `deviceStore` for the device. Read [apps/desktop-next/docs/ARCHITECTURE.md](../../apps/desktop-next/docs/ARCHITECTURE.md), "State".
- **Logic with no UI.** Sorting, labels, parsing and defaults go in a plain function with unit tests.
  Shared session labels and grouping live in `apps/desktop-next/src/shared/view-models` and in the Rust crate `nexus-view-models`.
- **Style and motion.** Use components from `@/ui` and the tokens in `src/renderer/src/ui/tokens.css`.
  `npm run shots <feature>` shows the result in light and dark.

### The desktop shell

- Main process: `apps/desktop-next/src/main/`. It owns windows, menus, links, the tray, the Browser view and updates.
  It never talks to Gateway.
- Host process: `apps/desktop-next/src/host/`. It owns sign-in, tokens, sockets and the engine's lifecycle.
  It starts `nexus-host` and connects to Gateway.
- Page: `apps/desktop-next/src/renderer/src/`. It has no Node, no token and no socket.
  `src/renderer/src/services/platform/` is its only door to the outside.

### A CLI command

- A built-in command gets a module in `apps/cli/src/` and a match arm in `apps/cli/src/cli.rs`.
- Product commands (`nexus <product> <verb>`) come from Gateway's module manifests at run time. They need no CLI code.
- The Rust CLI matches the TypeScript CLI's output, exit codes and errors (`apps/cli/src/lib.rs`). Keep that behavior.
- Add its tests as a file in `apps/cli/tests/` and add a `mod` line in `apps/cli/tests/it.rs`.

### A shared Rust crate

- Put shared session logic in `crates/nexus-workbench`. Put the core protocol's types and conformance cases in
  `crates/nexus-protocol` and `crates/nexus-protocol-fake`.
- Add unit tests beside the code and integration tests in `crates/<crate>/tests/`.
- Shared crates start processes through `nexus_workbench::process` and tasks through `nexus_task`.
  `crates/clippy.toml` enforces both.

### A Gateway call

- In Rust, name the path once in `crates/nexus-client/src/`, in the module for its area.
  `crates/nexus-client/src/audit.rs` shows the pattern: a constant or a function per route.
  Test the path in a sibling `*_tests.rs`, as `crates/nexus-client/src/audit_tests.rs` does.
- In the Electron app, add a REST domain in `apps/desktop-next/src/shared/rest/<domain>.ts`.
  Call it from a model through `call(...)` from `@/services/platform`. Never write `fetch`, `WebSocket`,
  `localStorage` or `window.nexus` outside `services/`.
- If the core protocol has the operation, call it through `core(server).call(...)` from a model.
- Check the route in the [Gateway's HTTP contract](https://api.nexus.inc/v1/openapi.json) first.

### A kit change

- Edit `packages/kit/src/` and add a `*.test.ts` beside the file you change.
- Export new public code from `packages/kit/src/index.ts`, or add a subpath to `exports` in `packages/kit/package.json`.
- The phone app imports the kit from source, so a kit change reaches it at once.
- `apps/desktop-next/src/shared/nexus-kit` is a copy of the kit in the Electron app. Run `npm run core:sync` in
  `apps/desktop-next` after a kit change; do not edit the copy by hand.
- After the merge, `.github/workflows/kit-release.yml` publishes `kit-<commit sha>` for other repositories.
  "The kit as a dependency" in the [README](../../README.md#the-kit-as-a-dependency) says how to bump a pin.

### A plugin

- Copy `plugins/template` and follow its [README](../../plugins/template/README.md).
- `plugins/examples/hello-nexus` is a working example.
- The manifest rules are in [docs/plugins/manifest.md](../plugins/manifest.md). Publishing is in [docs/plugins/publishing.md](../plugins/publishing.md).

## How state moves in the desktop app

1. The page asks `services/platform` for data. For sessions it uses the core protocol client in `src/shared/nexus-kit`.
2. In Electron, the host process adds the token and carries the connection to `nexus-host` or to Gateway.
   The page never sees the token or opens a socket itself.
3. Models hold the state: live sessions in `models/sessions`, server data in TanStack Query, device data in
   `kept`, `scopedStore` and `deviceStore`.
4. Views read models with hooks and subscribe only to what they draw.

A change on a server goes through `ask` or `inSession` in `models/change`. It makes the idempotency key and retries
the call with the same key. Read [apps/desktop-next/docs/ARCHITECTURE.md](../../apps/desktop-next/docs/ARCHITECTURE.md)
for the full state map.

## Rules that keep the app fast

The Electron app measures draws, start, scroll, streaming and typing.
`npm run check` includes the draw check (`apps/desktop-next/dev/draws.ts`), and `npm run perf` measures speed.
In short:

- Read only the state a view shows. A view that reads all session rows draws on every streamed token.
- Keep the same object for content that did not change, so rows below it do not draw again.
- Load views and large parts with `part(() => import(...))` or another lazy import.
- Use `AnimatedList`, `Swap`, `Collapse` and the other parts in `@/ui` for movement.
- Do not put `backdrop-filter` on things that move. Do not use `+` or `~` after a bare element in CSS.
- A scrolling list stays in the page; use the virtualized transcript and sidebar lists.
- Nothing runs while the app is closed, hidden or out of sight when it does not need to.

`DRAWS=1 npx tsx dev/draws.ts` lists what drew more than the limit.
The Electron app's own guide lists the limits and the traps.
The architecture ratchet counts only the session engine: it blocks growth of the fields of `LiveState` and `Inner`,
the files with an `impl Workbench` block, and the lines of `crates/nexus-workbench/src/lib.rs`.
Run it before you push:

```sh
python3 .github/scripts/architecture_check.py
```

If a count must grow, raise the baseline with `--update` and say why in the pull request.
`--update` only lowers those limits. Raise one by hand and say why in the pull request.

## Run and write tests

Run the commands from the repository root unless a command says otherwise.
Set `CARGO_PROFILE_DEV_DEBUG=0` to keep debug info off. It fills disks fast.
If many tests fail with "too many open files", raise the limit first: `ulimit -n 65536`.

Locally, run only the tests of the modules you changed: add the module path as a filter.
For example, `cargo test --locked -p nexus-agents entry::`, or for the Electron app
`cd apps/desktop-next && npx vitest run src/renderer/src/features/sidebar`.
CI runs the full suites in the table on every pull request that is ready for review. Do not run them locally.
Look at a failure outside your change only when CI reports it.

| Part | Full suite (CI) | CI workflow |
| --- | --- | --- |
| One shared crate | `cargo test --locked -p nexus-agents` | `crates.yml` |
| All shared crates | `cargo nextest run --locked --workspace --exclude nexus-cli --all-features` | `crates.yml` |
| Electron app | `cd apps/desktop-next && npm run check` | `desktop-next.yml`, called by `desktop.yml` |
| CLI | `cargo nextest run --locked -p nexus-cli` | `cli.yml` |
| Kit and phone app | `npm ci`, then `npm test` | `mobile.yml` |
| Ratchet | `python3 .github/scripts/architecture_check.py` | `architecture.yml` |

CI runs the Rust tests with `cargo nextest run`. Either runner works locally.
The merge queue also runs the CLI suite with `--no-default-features`.

How to write each kind of test:

- **Rust rules.** A unit test in an inline `mod tests` or a sibling `*_tests.rs`.
- **Electron views and models.** Vitest tests sit beside the code as `*.test.ts`.
  Use the fakes in `apps/desktop-next/dev/fake/`. For a view, run `npm run shots <feature>` and look at the pictures.
- **The Electron app with the real engine.** Run `npm run core:check` with `NEXUS_HOST_BINARY`.
  The long checks are described in [apps/desktop-next/docs/CONTRIBUTING.md](../../apps/desktop-next/docs/CONTRIBUTING.md).
- **Agent sessions.** Use the stand-in agents in `crates/nexus-workbench/src/bin/`, such as `fake-claude.rs`, instead of a real agent.
- **CLI commands.** Run the binary against a local stand-in for Gateway, as `apps/cli/tests/no_account.rs` does.
- **Kit and phone app.** Vitest. The root `vitest.config.ts` turns `expo` and `react-native` imports into empty modules.

Every fix lands with a test that fails before the change.

## Debug

Electron app variables:

| Variable | Effect | Where it is read |
| --- | --- | --- |
| `NEXUS_URL` | The Gateway to use. | `apps/desktop-next/src/host/settings.ts` |
| `NEXUS_HOST_BINARY` | The `nexus-host` engine binary to run. | `apps/desktop-next/src/main/host.ts`, `scripts/get.mjs` |
| `NEXUS_REPO` | Another Nexus checkout for `npm run host:build`, `fake:build` and `core:sync`. | `apps/desktop-next/scripts/*.mjs` |
| `NEXUS_FAKE_SERVE` | The made-up protocol server binary. | `apps/desktop-next/dev/fake/server.ts` |
| `NEXUS_ELECTRON_LOCAL_ONLY=1` | Start without a Nexus account. | `apps/desktop-next/src/host/auth.ts` |
| `NEXUS_ELECTRON_ENGINE_URL` | A fake engine in a development build. | `apps/desktop-next/src/host/local.ts` |
| `NEXUS_DESKTOP_AGENT_SANDBOX=on` | Turn on the engine's agent sandbox. | `apps/desktop-next/src/host/paths.ts` |
| `NEXUS_DESKTOP_DATA_DIR` | Another data folder. | `apps/desktop-next/src/host/paths.ts` |

CLI variables:

| Variable | Effect | Where it is read |
| --- | --- | --- |
| `NEXUS_URL` | The Gateway to use when no config file is saved. | `crates/nexus-client/src/config.rs` |
| `NEXUS_CONFIG` | Another path for the config file of `nexus-client`. The default is `~/.nexus/factory/config.json`. | `crates/nexus-client/src/config.rs` |
| `NEXUS_API_KEY` | An API key for one run, instead of the saved config. | `crates/nexus-client/src/config.rs` |

Point the Electron app at a local Gateway like this, from `apps/desktop-next`:

```sh
NEXUS_URL=http://localhost:8080 npm run dev
```

For the CLI:

```sh
NEXUS_URL=http://localhost:8080 cargo run --locked -p nexus-cli -- help
```
