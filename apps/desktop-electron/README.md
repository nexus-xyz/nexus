# Nexus Desktop (Electron, experimental)

This is an experimental Electron build of the Nexus desktop app.
It is for the people who compare it with the GPUI app in `apps/desktop`.
It covers the main loop: open the app, start a local or cloud session, follow the agent, answer its questions.

## Run it

```sh
npm ci
npm run dev           # hot reload
npm run build && npx electron .
npm test              # unit tests for the timeline, deltas and sequence logic
npm run typecheck
```

The app needs a local service.
It starts the installed Nexus app in service mode when it finds one.
Otherwise it starts `nexus-host` from `resources/bin`.
Run `npm run host:build` to build that binary, or set `NEXUS_HOST_BINARY` to a binary you built.

To try it without an account, start it with `NEXUS_ELECTRON_LOCAL_ONLY=1` and the service with `NEXUS_BYO_PROVIDERS=1`.
Local sessions then run on the agents installed on this computer.

## Package it

```sh
npm run host:build
npm run package       # dmg and zip on macOS, nsis on Windows, AppImage and deb on Linux
```

Signing reads its secrets from the environment, as the GPUI release does.
macOS notarizes with `APPLE_API_KEY`, `APPLE_API_KEY_ID` and `APPLE_API_ISSUER`.
Windows signs with Azure Trusted Signing through `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT` and `AZURE_SIGNING_PROFILE`.
The bundle id is `xyz.nexus.desktop-electron`, so this build installs beside the GPUI app and never takes its updates.

## How it is built

The app has three processes.

1. The main process (`src/main`) owns windows, menus and the OS.
   It does no network or session work.
2. The host process (`src/host`) is an Electron utility process.
   It holds the socket to the local service, one relay link per cloud machine, and the account token.
   It keeps these when a window reloads or crashes.
3. Each window (`src/renderer`) is a sandboxed React page.
   It talks to the host process over a `MessagePort`, through `window.nexus` from the preload script.

The window never sees a token or a socket.
The page loads from `app://nexus/`, not `file://`.
The packaged binary has its Electron fuses set: no `ELECTRON_RUN_AS_NODE`, no `NODE_OPTIONS`, and asar integrity checks.

The wire protocol is the one the GPUI app uses.
[docs/HOST-PROTOCOL.md](docs/HOST-PROTOCOL.md) describes the calls this app makes.
[docs/VISUAL-SPEC.md](docs/VISUAL-SPEC.md) lists the measurements taken from the GPUI views.

## Decisions to reassess

- The app shares the GPUI app's token store and service data folder.
  A person signed in to one is signed in to the other, and both show the same local sessions.
- When the GPUI app owns the local sessions, this app says so and does not take them over.
- Windows gets cloud sessions only, as the local service does not run there yet.
- Requests to Gateway carry the client name `desktop-electron/<version>`, so its traffic is easy to separate.
- A new local session uses the agent's own subscription when its CLI is installed, and Nexus credits otherwise.
- The window asks for the session list before the full overview.
  The overview waits for every agent's model list, which can take more than 30 seconds on a cold service.
- The last project list is kept in the window's storage and drawn at once on the next open.

## Not built yet

The Nexus assistant, Inbox, Artifacts, the workbench side panel (changes, files, terminal, browser), settings pages, subsessions, attachments, slash commands and auto-update.
