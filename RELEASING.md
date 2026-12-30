# Releasing

This repository ships six kinds of artifact: the desktop app, the `nexus` CLI, the phone app, the `@nexus/kit`
package, the core protocol's client for npm and the shared crates. Each has its own version and its own tags. The record of what changed is GitHub
Releases ([CHANGELOG.md](CHANGELOG.md)).

## Versions

| Artifact | Where it is set |
| --- | --- |
| Nexus Desktop (`apps/desktop-next`) | `version` for a build beside the older app, and `versionInstalled` for a release that takes its place, in `apps/desktop-next/package.json` |
| `nexus-host` (`crates/nexus-host`) | `crates/nexus-host/VERSION`. Never lower it |
| `nexus` CLI (`apps/cli`) | the root `VERSION` file |
| Phone app (`apps/mobile`) | `apps/mobile/VERSION`, with the version in `app.json` |
| `@nexus/kit` (`packages/kit`) | none: each release is one commit |
| `@nexus-xyz/protocol` (built from `packages/kit`) | the version given to `pack-client.mjs` |
| `nexus-client` | `version` in `crates/nexus-client/Cargo.toml` |
| `nexus-client-core`, `nexus-credentials`, `nexus-agent-memory`, `nexus-agents`, `nexus-providers`, `nexus-local-agents` | `[workspace.package] version` in the root `Cargo.toml` |

The root `VERSION` file is the CLI's version. `apps/cli/build.rs` reads it through `build/version.rs` and adds the
git short sha, so `nexus version` says `<VERSION>+<sha>`. The `version` in the CLI's own `Cargo.toml` (from the
workspace) is not used by the CLI.

`VERSION` does not set the desktop app's version. That comes from `apps/desktop-next/package.json`.
`nexus-host` reads `VERSION` only to get the git sha it adds to the host's version.

The crates' versions are separate again. `nexus-client` has its own. The other six take the workspace version.
None is published to crates.io yet. The internal crates (`publish = false`) are never released on their own.

## How each artifact is released

The desktop app, the CLI and the phone app are released by a run by hand of a workflow on `main` (Actions → the
workflow → Run workflow). A tag pushed by hand starts nothing. The run creates the tag itself, on the commit it
releases, with its own token. Each workflow's header comment says what it publishes and what its environment needs.

| Artifact | Workflow | Tag |
| --- | --- | --- |
| Desktop, installed stable | `desktop-next-release.yml`, channel `stable`, place `installed` | `v<x.y.z>` |
| Desktop, installed beta | `desktop-next-release.yml`, channel `beta`, place `installed` | `v<x.y.z>-beta.<N>`, a prerelease |
| Desktop, beside beta | `desktop-next-release.yml`, channel `beta`, place `beside` | `desktop-next-v<x.y.z>-beta.<N>`, a prerelease |
| Desktop, dry run | `desktop-next-release.yml`, `dry_run` on | none |
| Switch of the older GPUI app | `desktop-next-release.yml`, `switch_to` a version or `off` | none |
| Move the Electron feed back | `desktop-next-release.yml`, `move_back_to` set to a published version | none |
| CLI | `cli-release.yml`, `dry_run` off | `cli-v<VERSION>`; a beta (`cli-v<x.y.z>-<pre>`) is a prerelease |
| Phone app | `mobile-release.yml`, `dry_run` off | `mobile-v<apps/mobile/VERSION>` |
| Kit | `kit-release.yml`, on its own for each push to `main` that changes `packages/kit` | `kit-<commit sha>`, a prerelease |
| `@nexus-xyz/protocol` | none yet: by hand, see below | none |
| Crates | none yet | none |

`release.yml` keeps its file name: the downloads bucket trusts its cloud identity only for that file on `main`.
Its `next` job checks the files again, makes the tag, uploads them and moves the feed. `desktop-next-release.yml`
calls it for a release, a feed move back and the switch.
With `next=back`, `release.yml` moves only the Electron feed. It does not change the older app’s `latest.json`.
The older GPUI app gets no new releases. People who still run it get Nexus Desktop through `latest.json` and its
`next` entry, as the switch in [apps/desktop-next/docs/RELEASE.md](apps/desktop-next/docs/RELEASE.md) describes.

The desktop app's release design and steps are in [apps/desktop-next/docs/RELEASE.md](apps/desktop-next/docs/RELEASE.md).
What to do for a user who is stuck on an old version is in
[apps/desktop-next/docs/STUCK-UPDATES.md](apps/desktop-next/docs/STUCK-UPDATES.md).
The phone app's release is in [apps/mobile/README.md](apps/mobile/README.md), "Releases".

### The core protocol's client for npm

`@nexus-xyz/protocol` is the client, the session store and the types of `packages/kit/src/protocol`. It is not published yet.
Version 2 of the protocol ships first. A person with rights to the `@nexus-xyz` scope on npm then runs, on a clean `main`:

```sh
npm ci
npm test
out="$(mktemp -d)"
node packages/kit/scripts/pack-client.mjs <version> "$out"
npm publish "$out"/*.tgz --access public
```

The script builds and packs, and publishes nothing. `client-package.test.ts` installs the packed file in an empty project,
runs it and checks its types.

A published version never changes. To fix a release, release the next number.

## Before you release

1. Make sure the commit is on `main` and its checks are green.
2. For the CLI, the phone app or a crate, raise the version in a pull request first, and merge it.
3. For the desktop app, set `versionInstalled` or `version` in `apps/desktop-next/package.json` in a pull request first, and merge it.
