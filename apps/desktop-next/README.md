# Nexus Desktop on Electron

This is the Nexus app people install on Mac, Windows and Linux. The same page also runs in a browser.
The app uses Electron for its windows, menus, tray and Browser.
Its sessions run in a separate Rust service, `nexus-host`, so they go on when a window closes.

**New here? [docs/START.md](docs/START.md)**: from a clone to the running app in a few minutes, the daily loop, and how to send a pull request.

```sh
cd apps/desktop-next
npm ci
npm run dev:web       # in a browser, with made-up data
npm run dev:fake      # in Electron, with made-up data
npm run dev           # in Electron, with your own account and sessions
npm run try           # the built app, as a person would have it
npm run check         # types, lint, tests and speed
```

[docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) has the other commands and says how to add a feature.
Built apps to install, also for Intel Macs, are on each nightly run of [build](https://github.com/nexus-xyz/nexus/actions/workflows/desktop-next-build.yml) for a week. They are not signed.
To install a release, see [docs/INSTALL.md](docs/INSTALL.md).

The older GPUI app updates to Nexus Desktop through `latest.json` and its `next` entry.
[docs/RELEASE.md](docs/RELEASE.md) says how releases and the switch work.

## The engine

Sessions on this computer run in `nexus-host`, from `crates/nexus-host` in this repository. `src/shared/nexus-kit/README.md` names the commit this app is made for.
GitHub builds it for each system, once for each commit, together with the made-up server. `npm run get` fetches both, and the commands above do so by themselves.
The app takes the first of these: `NEXUS_HOST_BINARY`, `resources/bin`, and on a Mac or on Windows the engine inside the installed Nexus app.
`npm run host:build` builds one from this checkout, or from the one that `NEXUS_REPO` names.

Without an account, pick "Continue without an account", or start with `NEXUS_ELECTRON_LOCAL_ONLY=1`.
Sessions then run on the agents installed on this computer.

## Package it

```sh
npm run host:build
npm run package       # dmg and zip on macOS, nsis on Windows, AppImage and deb on Linux
```

What this makes is for trying: it never updates itself.
The bundle id is `xyz.nexus.desktop-electron`, so this build installs beside the older GPUI app and never takes its updates.

## How it is built

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the processes, the layers and where state lives.
[docs/CORE-PROTOCOL.md](docs/CORE-PROTOCOL.md) describes how the page talks to Gateway and to the local service.
[docs/VISUAL-SPEC.md](docs/VISUAL-SPEC.md) lists the layout, sizes and UI strings the app follows.
[docs/WEB.md](docs/WEB.md) says how the page runs on a website, and [docs/WORDS.md](docs/WORDS.md) how it names things.

## Decisions to reassess

- A release made for the older app's place takes its id, file names and folders, so the older updater installs it.
  A build beside it has its own id and state.
- Requests to Gateway carry the client name `desktop-electron/<version>`, so its traffic is easy to separate.

## Licence

MIT, as the rest of this repository ([LICENSE](../../LICENSE)). [NOTICE](NOTICE) names what comes from others: logos, icons and fonts. Nexus's own names and marks are not under that licence: [TRADEMARKS.md](../../TRADEMARKS.md).
