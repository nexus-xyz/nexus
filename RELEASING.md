# Releasing

This repository ships six kinds of artifact: the desktop app, the `nexus` CLI, the phone app, the `@nexus/kit`
package, the core protocol's client for npm and the shared crates. Each has its own version and its own tags. The record of what changed is GitHub
Releases ([CHANGELOG.md](CHANGELOG.md)).

## Versions

| Artifact | Where it is set |
| --- | --- |
| Nexus Desktop (`apps/desktop`) | `version` in `apps/desktop/Cargo.toml` |
| `nexus-host` (`crates/nexus-host`) | `crates/nexus-host/VERSION`. Never lower it |
| `nexus` CLI (`apps/cli`) | the root `VERSION` file |
| Phone app (`apps/mobile`) | `apps/mobile/VERSION`, with the version in `app.json` |
| `@nexus/kit` (`packages/kit`) | none: each release is one commit |
| `@nexus-xyz/protocol` (built from `packages/kit`) | the version given to `pack-client.mjs` |
| `nexus-client` | `version` in `crates/nexus-client/Cargo.toml` |
| `nexus-agents`, `nexus-providers`, `nexus-local-agents`, `nexus-agent-memory` | `[workspace.package] version` in the root `Cargo.toml` |

The root `VERSION` file is the CLI's version. `apps/cli/build.rs` reads it through `build/version.rs` and adds the
git short sha, so `nexus version` says `<VERSION>+<sha>`. The `version` in the CLI's own `Cargo.toml` (from the
workspace) is not used by the CLI.

`VERSION` does not set the desktop app's version. The app's version is `version` in `apps/desktop/Cargo.toml`.
The app and `nexus-host` read `VERSION` only to get the git sha they add to the host's version.
While `apps/desktop` is here, raise `crates/nexus-host/VERSION` with it: the old app asks for a host of its own version.

The crates' versions are separate again. `nexus-client` has its own. The other four take the workspace version.
None is published to crates.io yet. The internal crates (`publish = false`) are never released on their own.

## How each artifact is released

The desktop app, the CLI and the phone app are released by a run by hand of a workflow on `main` (Actions → the
workflow → Run workflow). A tag pushed by hand starts nothing. The run creates the tag itself, on the commit it
releases, with its own token. Each workflow's header comment says what it publishes and what its environment needs.

| Artifact | Workflow | Tag |
| --- | --- | --- |
| Desktop, stable | `release.yml`, channel `stable` | `v<x.y.z>` |
| Desktop, beta | `release.yml`, channel `beta` | `v<x.y.z>-beta.<N>`, a prerelease |
| Desktop, rehearsal | `release.yml`, channel `rehearsal` | none |
| CLI | `cli-release.yml`, `dry_run` off | `cli-v<VERSION>`; a beta (`cli-v<x.y.z>-<pre>`) is a prerelease |
| Phone app | `mobile-release.yml`, `dry_run` off | `mobile-v<apps/mobile/VERSION>` |
| Kit | `kit-release.yml`, on its own for each push to `main` that changes `packages/kit` | `kit-<commit sha>`, a prerelease |
| `@nexus-xyz/protocol` | none yet: by hand, see below | none |
| Crates | none yet | none |

To release the desktop app step by step, follow `apps/desktop/packaging/RELEASE-YOURSELF.md`. The desktop's release
design, and what the release needs, are in `apps/desktop/packaging/RELEASE.md` and
`apps/desktop/packaging/ON-DEMAND-RELEASE.md`. The phone app's are in `apps/mobile/README.md`, "Releases".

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
