# Releases

A release is a signed beta that people install, and that updates itself. It installs beside today's app (`apps/desktop`), with a name, sessions and a feed of its own.

| Workflow | What it makes | Signed | Updates itself |
| --- | --- | --- | --- |
| [desktop-next-build](../../../.github/workflows/desktop-next-build.yml) | The app after every push to main, for trying it, kept a week | No | No, and its settings say so |
| [desktop-next-release](../../../.github/workflows/desktop-next-release.yml) | A beta | Yes | Yes |

## Release a beta

Actions › desktop-next-release › Run workflow, on main. **Dry run** is ticked: it builds, signs, asks Apple and opens the final files, and publishes nothing. The files are on the page of the run for three days.

1. It takes the newest commit on main whose checks and long checks (`desktop-next-daily`) are green. If the newest long check is old, run that by hand on main first. A dry run takes any commit.
2. The version is the one in `package.json` with the next number: `0.1.0-beta.1`, `0.1.0-beta.2`. The tags `desktop-next-v…` say which are taken.
3. One job for each system packs the app. It runs code from npm and crates, so it holds no secret.
4. One job signs, with the secrets of the `release` environment. It runs nothing from npm, and cannot publish.
5. The final files are opened on each system, and a session runs.
6. A job in [release.yml](../../../.github/workflows/release.yml) checks every name, hash and signature again, sets the tag, uploads the files, and last moves the feed. The bucket gives its identity to that file on main only. This job holds no signing secret.

If it breaks while it uploads, the feed has not moved and nobody got anything: run it again for the next number.

## Go back

Run the same workflow with **move_back_to** and a version that was published, without the dry run tick. Nothing is built. Whoever has not updated yet stays or gets that version. Whoever has the newer one keeps it, because no app installs an older version. For them, fix it and release the next number.

## Where it is

```text
https://downloads.nexus.inc/desktop-oss/beta/
    0.0.0-beta.1/latest-mac.yml  latest.yml  latest-linux.yml   the feed: which version is the newest. Never cached
    0.1.0-beta.1/                                               its files, written once, never changed
        nexus-electron-0.1.0-beta.1-macos-arm64.dmg             to install
        nexus-electron-0.1.0-beta.1-macos-arm64.zip             what a Mac updates from
        …
        latest-mac.yml …                                        for the way back
        SHA256SUMS                                              written last: all the files are there
```

The downloads server serves only the folders of versions and a few names. So the feed is in the folder of a version that no app ever had. Today's app reads `latest.json` in the folder above, which nothing here writes, so neither app gets the other's update.

**A folder with a proper name later.** The address is built into each app, so the old one must stay for as long as somebody has an app that reads it:

1. The downloads server serves the new folder, and the publisher may write there.
2. A release has the new address in it (`electron-builder.release.cjs`) and is published in both places.
3. From then on only the new one moves. The old feed stays at that release, which leads everyone who comes late to the new address.

## What an update does

It downloads by itself, and the person chooses when to restart. The engine is a program of its own and runs on, with its agents. Sign-in and sessions stay where they are. The engine makes way for its newer one later, when nothing runs in it.

| System | Whose update is it? | How it installs |
| --- | --- | --- |
| Mac | The system compares the signature with the app's own | By itself on restart |
| Windows | Our updater signature | By itself on restart |
| Linux, AppImage | Our updater signature | By itself on restart |
| Linux, `.deb` | It installs nothing | The app shows Download. The person opens the file |

The updater signature is made with the key that also signs today's app (minisign). It covers the version, the name and the hash of a file (`scripts/release/statement.mjs`), and is in the feed. The app has the public keys (`build/updater-keys.txt`, the same list as `apps/desktop/packaging/updater-keys.txt`; the release stops when they differ). It asks before anything may be installed, and also before an install on quit (`src/main/signature.ts`). Without a signature that fits, the download is deleted. A build without a key has no updates at all.

Nexus has no certificate for Windows yet, so Windows warns when a person first opens the installer, as with today's app.
