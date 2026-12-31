# Releases

A release is a signed app that people install, and that updates itself. It is made for one of two places:

| Place | What it is | Versions | Tags |
| --- | --- | --- | --- |
| `beside` | An app beside the older GPUI app, with a name, sessions and a feed of its own. Only a beta, for the team | `version` in `package.json`: 0.1.0-beta.1 | `desktop-next-v…` |
| `installed` | The app that takes the older GPUI app's place: its id, its file names and its folder. Beta and stable | `versionInstalled`: 0.16.0-beta.1, 0.16.0 | `v…`, as the older app has |

Publishing an `installed` version offers it to nobody who has the older GPUI app. That is [the switch](#the-switch).

| Workflow | What it makes | Signed | Updates itself |
| --- | --- | --- | --- |
| [desktop-next-build](../../../.github/workflows/desktop-next-build.yml) | The app each night, and after a push that changes how it is packed. For trying it, kept a week | No | No, and its settings say so |
| [desktop-next-release](../../../.github/workflows/desktop-next-release.yml) | A release | Yes | Yes |
| [desktop-next-switch](../../../.github/workflows/desktop-next-switch.yml) | Nothing to keep. It proves the switch, from published packages of the older app | With a made-up key | From the same computer |

## Release a version

Actions › desktop-next-release › Run workflow, on main. **Dry run** is ticked: it builds, signs, asks Apple and opens the final files, and publishes nothing. The files are on the page of the run for three days.

1. The release uses the newest commit on `main` that passed both the app checks and `desktop-next-daily`.
   One successful run must pass `types and lint`, `tests` and `smoke` on that exact commit.
   This can be a `desktop-next` push on `main` or a `desktop` merge queue run in this repository.
   The queue names each job `desktop-next / …`. Skipped jobs do not count.
   The push repeats the app checks unless the queue passed all of them. It still builds and checks the website.
   To start the long checks during or after the push, use `gh workflow run desktop-next-daily.yml --ref main -f candidate=main`.
   Set `candidate` to the full commit SHA to reject a dispatch if `main` moved. Use the SHA in the run title for the release.
   A dry run can use any commit on `main`.
2. A beta is the version of its place with the next number. The tags say which are taken. A stable one is the version itself.
3. One job for each system packs the app. It runs code from npm and crates, so it holds no secret.
4. As soon as both Mac builds finish, one job signs and notarizes them. Another job waits for those files and the Windows and Linux builds. It signs all files for the updaters and writes the feeds. Both jobs use the `release` environment. Neither runs npm or can publish.
5. Each system opens its installer and runs a session while the updater job signs the files.
   Windows and Linux start after their builds. Both Macs wait for Apple's checks.
   The tests and the updater job download the same artifacts by ID.
   The signatures go in separate files or in the feeds. They do not change the installers.
   Publication requires all four smoke tests and the signature checks.
6. A job in [release.yml](../../../.github/workflows/release.yml) checks every name, hash and signature again, sets the tag, uploads the files, and last moves the feed. The bucket gives its identity to that file on main only. This job holds no signing secret.

If it breaks while it uploads, the feed has not moved and nobody got anything: run it again for the next number.

## The switch

People who have the older GPUI app get this one through the updater they have. It puts the new files in the place of the old ones and starts them. So nobody installs anything, and the icon, the `nexus://` links and, on a Mac, the permissions stay.

The older GPUI app opens on macOS 11 and 12, and this one does not. So it goes in two steps, which can follow each other the same day:

- First everybody gets a version of the older app that looks at the system. Its feed says so with `readsNext`.
- That version reads one more entry of `latest.json`, `next`: this app, for each system with a version, a signature and the oldest system it opens on. It takes it only if the computer has that, and on a Mac the downloaded app itself must say the same. Earlier versions ignore the entry, so they always get the first step first. On a system that is too old, the older app stays and its settings say why.

Its files have a signature that says `next` and for which system. The older app takes nothing else from that entry, and refuses such a file as an update of its own.

1. The feed of the channel has a version of the older app with `readsNext`.
2. `desktop-next-switch`, run by hand for that **channel**, is green for every system that is switched. It starts from the version in the feed, and tries stable twice: as it is, and for somebody who chose Beta there.
3. Release a version of this app with **place** `installed`. Its files are opened on each system. Nobody hears of it yet. Install it on a computer that has the older app and look.
4. Run the workflow with **place** `installed`, **switch_to** that version, **systems** that take part, and without the dry run tick. It builds nothing, and writes `next` for these systems and for no other. It stops if the feed's version does not look at the system first.
5. Do beta first, and stable as a run of its own on another day.

**A newer version of this app** is offered to people on the older app only by step 4 with that version. Whoever has switched gets it by this app's own feed.

**Stop it**: step 4 with **switch_to** `off`. Whoever has not switched stays on the older app, and whoever has keeps the new one. The older app can be installed over it again, and its sessions, settings and sign-in are as they were. Two things are not: its start at login is off, and if a second copy of the older app was on the computer, so are the schedules that came over.

**A slow connection.** The older app gives a download ten minutes, about 2 Mbit/s for these files, and starts again from the beginning after 1, 2, 4 minutes and so on, at most an hour. It works on meanwhile. After three failures its settings offer a download by hand: the beta on this repository's releases page, where the switch puts the links, and stable on nexus.inc/download.

The older app takes no download over 512 MB, and `check.mjs` stops a release that has one. [ARCHITECTURE.md](ARCHITECTURE.md) says what comes over ("Taking the older app's place").

## Go back

Run `desktop-next-release.yml` with **move_back_to** set to a published version. Clear **Dry run**.
This calls `release.yml` with `next=back`. It moves only the Electron feed and builds nothing.
It does not change `latest.json` or stop [the switch](#the-switch). Use **switch_to** `off` to stop the offer.
People who already installed a newer version keep it. For them, fix the problem and release a newer version.

## Where it is

```text
https://downloads.nexus.inc/desktop-oss/beta/
    latest.json                                                 the feed of the older GPUI app. Only the switch writes in it from here, and only `next`
    0.0.0-beta.1/latest-mac.yml  latest.yml  latest-linux.yml   the feed of `beside`: which version is the newest. Never cached
    0.0.0-beta.2/…                                              the feed of `installed`, beta. Stable: /desktop/stable/0.0.0/
    0.1.0-beta.1/                                               its files, written once, never changed
        nexus-electron-0.1.0-beta.1-macos-arm64.dmg             to install
        nexus-electron-0.1.0-beta.1-macos-arm64.zip             what a Mac updates from
        …
        latest-mac.yml …                                        for the way back
        next.json                                               only `installed`: what the switch puts into latest.json
        SHA256SUMS                                              written last: all the files are there
```

The downloads server serves only the folders of versions and a few names. So the feed is in the folder of a version that no app ever had. The older app reads `latest.json` in the folder above, where this one is only under `next`, so neither app gets the other's update by accident.

**Who reads which feed.** An `installed` build has both, and Settings › About and updates has the choice, which comes over from the older app. Stable reads stable. Beta reads both and takes the newer release, so after stable 0.16.0 everybody on Beta gets it too, and then the next beta, which must be 0.16.1-beta.1 or later. No app installs an older version. `beside` has only its beta.

**A folder with a proper name later.** The address is built into each app, so the old one must stay for as long as somebody has an app that reads it:

1. The downloads server serves the new folder, and the publisher may write there.
2. A release has the new address in it (`electron-builder.release.cjs`) and is published in both places.
3. From then on only the new one moves. The old feed stays at that release, which leads everyone who comes late to the new address.

## The engine of a release

Each system's build takes the engine that main already compiled from the same commit, and compiles it only when there is none. main compiles it when the app moves to a new commit of the engine, and GitHub signs that it did (`sign-engine` in `.github/workflows/desktop-next-build.yml`). The release takes the file only with that signature, from main, for that commit and system. Without one, for any reason, the build says so and compiles, which takes about 13 minutes longer. To have it signed again, start `desktop-next-build` by hand on main while GitHub has no engine of that commit in its cache.

## What an update does

It downloads by itself, and the person chooses when to restart. The engine is a program of its own and runs on, with its agents. Sign-in and sessions stay where they are. The engine makes way for its newer one later, when nothing runs in it.

| System | Whose update is it? | How it installs |
| --- | --- | --- |
| Mac | The system compares the signature with the app's own | By itself on restart |
| Windows | Our updater signature | By itself on restart |
| Linux, AppImage, and the folder that the older app has | Our updater signature | By itself on restart |
| Linux, `.deb` (only `beside`) | It installs nothing | The app shows Download. The person opens the file |

The updater signature is made with the key that also signs the older app (minisign). It covers the version, the name and the hash of a file (`scripts/release/statement.mjs`), and is in the feed. The app has the public keys of both channels (`build/updater-keys.txt` and `build/updater-keys-stable.txt`; the release stops when they differ from the trusted lists). An `installed` file has a second signature beside it (`.sig`), of the whole file, which the older app reads. It asks before anything may be installed, and also before an install on quit (`src/main/signature.ts`). Without a signature that fits, the download is deleted. A build without a key has no updates at all.

Nexus has no certificate for Windows yet, so Windows warns when a person first opens the installer, as with the older app.
