# Desktop releases on request

This page is the design of releases that a person starts from GitHub. A tag pushed by hand starts nothing. It is for the people
who release Nexus for desktop and for the people who set up the repository. The steps of a release are in
[RELEASE.md](RELEASE.md). The workflow is `.github/workflows/release.yml`.

## Conclusion

- Anyone in the team `eng` starts a release with "Run workflow" on `release.yml`, from `main`. Nobody needs an admin
  right or a tag.
- Nothing waits for an approval: no environment of a desktop release has a reviewer.
- An internal build signs in `release`, as stable does. It uploads from its own environment, `release-internal`,
  which holds no secret, with its own publisher account. It has no tag and no GitHub release.
- The internal build also runs each day at 08:00 in São Paulo, with no person. It builds only when `main` has a green
  commit that is newer than the last internal build.
- The app already reads an internal feed. Nothing in this repository published one until now.
- A request also publishes beta and stable. The `publish` job creates the tag.

| Channel | By request | By tag | Signs in | Publishes from |
| --- | --- | --- | --- | --- |
| internal | yes, once it is turned on | no tag exists | `release` | `release-internal` |
| rehearsal | yes | no | `release` | nothing; it reads the beta feed from `release` |
| beta | yes: `<version>-beta.<next N>` | no: the run makes `v<x.y.z>-beta.<N>` | `release` | `release` |
| stable | yes: the app's version | no: the run makes `v<x.y.z>` | `release` | `release` |

Every environment of a desktop release takes only the branch `main`. A run on a tag or on another branch uses that
ref's copy of the workflow, which no review checked, so it must not reach a secret or a publisher account. A run of
`main` uses the workflow that a reviewed pull request merged.

## Who can do what

| Action | Who | What limits it |
| --- | --- | --- |
| Ask for a `dry_run` or a rehearsal | Anyone in `eng` | It publishes nothing. A rehearsal signs with `release`'s secrets, as a beta would |
| Ask for an internal build | Anyone in `eng` | The commit is on `main` and green. The files go to Nexus staff only |
| Run the daily internal build | Nobody: the schedule | The same checks |
| Start a stable or beta release | Anyone in `eng`, by request | The same checks. The tag ruleset stops a change or deletion of a tag |
| Move a feed back | Anyone in `eng` | See "Rollback" |

No one approves a release. "Run workflow" needs write access to this repository, which every member of `eng` has. A
request builds only a commit that a pull request merged, on `main`, with a green `desktop` run. The workflow checks no
team.

## How a request runs

The inputs are the channel, the commit (`sha`) and `dry_run`. The `plan` job does these checks in order. A refused
request builds nothing.

1. The request runs from `main`. The workflow that reads a secret is always code that a pull request merged.
2. The channel takes requests. Internal is off until the repository variable `DESKTOP_INTERNAL_RELEASES` is `true`.
   Beta and stable need no switch.
3. The commit is on `main`, and its `desktop` run on `main` is green. An empty `sha` takes the newest such commit.
   `main` cancels a run when the next merge lands, so the head of `main` is often not green.
4. The version comes from `apps/desktop/Cargo.toml` at that commit. An internal build is
   `<version>-internal.<run number>`. The run number only grows, so a later build is always the newer version.
   A beta is `<version>-beta.<N>`, with the next `N` of its tags. Stable is `<version>`. A GitHub release of that
   version, or its tag on another commit, refuses the request: set the next version in `Cargo.toml`.
5. `dry_run` stops here. The run's summary says who asked, which commit, which version and which channel. It costs
   about one minute.
6. The builds run, then the `release` job signs in `release`. It hands the files to the `publish` job as a workflow
   artifact kept one day. The `publish` job runs in the channel's publisher environment. For beta and stable it
   first creates the tag `v<version>` on the commit, with the workflow's own token, so the tag starts no second
   run. Then it uploads, creates the GitHub release and moves the feed.
7. One internal run builds and publishes at a time. A second one waits, and a third one replaces the one that
   waits. The feed moves only forward.
8. After the feed moves, the job records the build as a deployment on its commit. The daily build reads that record.

A rehearsal does steps 1, 3, 4 and 6 in `release`, and publishes nothing. It signs with what `release` holds, and a
missing secret is a notice, not a failure: see [RELEASE.md](RELEASE.md), "Rehearse".

## What keeps internal and stable apart

- **Environments.** `release-internal` takes only the branch `main` and holds no secret. `release` takes only the
  branch `main` too, and holds every secret. Neither has a reviewer.
- **The publisher.** An internal build's `publish` job signs in as `GCP_INTERNAL_SERVICE_ACCOUNT`, which may write
  `desktop/internal/` only. The stable publisher's account is a variable of `release`, and an internal `publish` job
  cannot read it. The `release` job, which signs, has no cloud identity at all. The identity provider must let each
  account sign in only from its own environment, so an internal run never gets the beta or stable account.
- **The workflow.** `plan` sets the folder from the channel, and `feed.py` refuses a version or a folder of another
  channel. An internal build makes no tag and no GitHub release, because this repository's releases are public.
- **The lock.** Internal builds queue on their own group. A daily build never replaces a release that waits.

One limit is real. An internal build is signed with the stable updater key, as Nexus's internal builds always were. A
stable install of a Nexus employee reads the internal feed, and it trusts only that key. So an internal run reads a
key that every stable install trusts, from `release`, and the Apple signing secrets too. No copy of them exists in
another environment. An internal run still cannot write the stable folder: the bucket refuses its account. To remove
the limit, the app must check each channel's files against that channel's own key. That is later work, and it needs
an app change and a key rotation.

## The daily build

The schedule is `0 11 * * *` (11:00 UTC, 08:00 in São Paulo). GitHub can start a scheduled run late. The run does
nothing while `DESKTOP_INTERNAL_RELEASES` is not `true`: every job is skipped, and no runner starts.

It takes the newest commit of `main` with a green `desktop` run. It builds only when that commit is newer than the
commit of the last internal build. It shares the internal lock with requests, so two internal builds never run at
once.

Measured on the first rehearsal run of this workflow (2026-11-30):

| Job | Runner | Minutes |
| --- | --- | --- |
| `plan` | Linux | under 1 |
| `host` | Linux | 7.5 |
| `build`, Linux | Linux | 18 |
| `build`, Windows | Windows | 34 |
| `build`, macOS | macOS | more than 34.5 (the run was cancelled before it ended) |
| `release` | macOS | not measured yet (its limit is 60) |
| `publish` | Linux | not measured yet (its limit is 20) |

A day with a build costs at least 95 runner minutes, plus the `release` and `publish` jobs. A day with nothing new costs under one
minute. The cost is five runner slots for about 40 minutes, one of them a macOS runner.

## The app and the internal feed

The app supports the internal channel today:

- A build whose version is `<x.y.z>-internal.<N>` is an internal build (`crates/nexus-desktop-updates`).
- It reads `https://downloads.nexus.inc/desktop/internal/latest.json`.
- The download service gives that folder only to a signed-in Nexus employee. The app sends the session's token.
- A stable install of a verified employee also reads the internal feed, and moves to a newer internal build.
- An internal build never moves to stable or to the beta.

What is missing:

1. A publisher. Stage 1 adds it, and it stays off until the settings exist.
2. One writer for the folder. Nexus's earlier, private release pipeline still publishes `desktop/internal/` each day.
   Turn it off before this one is turned on.
3. A version rule. An internal build of `0.11.3` sorts below stable `0.11.3`. Raise `version` in
   `apps/desktop/Cargo.toml` on `main` after each stable release, or stable installs of employees get no internal build.
   Builds from 0.11.4 on also read the stable feed, so a late bump no longer leaves staff behind stable. It still
   delays their internal builds. The `plan` job now stops a beta or internal request whose version does not sort above
   the stable feed's (`packaging/above_stable.py`), before anything is built.
4. The manual fallback. A build made here does not set `NEXUS_DESKTOP_INTERNAL_INSTALL`, so a stuck internal build
   offers the public download page. The command names the staff bucket, and this repository's logs are public.
5. The installer bootstrap and the cleanup of old internal versions. The earlier pipeline did both. The publisher
   here cannot list the bucket, so the cleanup needs a lifecycle rule on the bucket.

## Tags

An internal build has no tag, so the tag ruleset does not change. This is the option with the fewest settings.

A stable or beta release needs a `v*` tag, because a GitHub release is a tag. The ruleset "release tags" has no rule
on creations, so anyone with write access creates one. Its rules on updates, deletions and force pushes stay. The
options were, shortest first:

| Option | How the tag is made | Settings it needs |
| --- | --- | --- |
| A, removed | A person with write access pushes the tag. | Remove the rule "restrict creations" from "release tags", and `release` takes `v*` tags. |
| B, built and set | The requested run goes on from `main`. After the signing, the `publish` job creates the tag with the workflow's own token. | Remove "restrict creations", and `release` takes only the branch `main`. |
| C, rejected | A GitHub App pushes or creates the tag. | The App on this repository, a ruleset bypass for it, and its secrets in an environment. |

Option A was removed because a tag run uses the workflow at the tagged commit, on any branch. With no reviewer, a
changed workflow on a pushed tag would read the signing secrets. A check in the workflow cannot stop it: the changed
copy skips the check. Only the environment's branches can, so `release` takes only `main`.

The ruleset also covers `cli-v*`, and "mobile release tags" covers `mobile-v*`. The `cli-release` and
`mobile-release` environments have no reviewer: anyone with write access releases the CLI and the mobile app. The
mobile app releases from a run on `main`, which makes its own tag.
To change only the desktop, move `v*` to a ruleset of its own.

Option C needs the most settings. If the App pushes the tag, the run belongs to the App, not to the person who
asked.

## Rollback

The app never installs an older version than the one it runs. So a rollback has two parts.

- **Stop the spread.** Move `latest.json` back to an older version's own `latest.json`, which its folder keeps.
  People who did not update yet stay on that version. "Run workflow" with the channel and `move_back_to` does it: see
  [RELEASE.md](RELEASE.md), "Move a feed back". It waits for no approval.
- **Bring people back.** Release the last good commit again under a newer version. People who took the bad version
  then update to good code. For internal, request an internal build with the `sha` of the last good commit: it gets a
  higher run number. For beta and stable, revert on `main`, set the next version, and request the release.

## Options we rejected

- Call the services' release workflow. It promotes a container image with a GitOps commit and builds nothing, and a
  public repository cannot call a workflow of a private one.
- A separate workflow file for internal builds. It would copy the build, sign and publish steps of `release.yml`.
- Internal builds from `v<x.y.z>-internal.<N>` tags. Each build would need an admin or a ruleset bypass, and would
  leave a public tag.
- A team `release-desktop` and a check of the requester. GitHub already asks write access for "Run workflow". The
  check would need a GitHub App that reads teams, its secrets and one more environment.
- Reviewers on `release-internal`. The daily build has no person to approve it.
- A separate updater key for internal builds now. Stable installs of employees read the internal feed and trust only
  the stable key, so they would stop updating.
- A full build for `dry_run`. The `rehearsal` channel does that. `dry_run` answers in one minute.
- A git tag per internal build as its record. A deployment on the commit does the same and adds no tag.
- A read of the feed's `commit` field in `plan`. It needs the bucket's identity before any build, in a job of its own.

## Settings

Each row is what a part needs. The rows on `release` and the ruleset are set.

| Setting | Value | Without it |
| --- | --- | --- |
| Environment `release-internal` | Branch `main` only, no reviewer, no secret. Variables: see [RELEASE.md](RELEASE.md), "Release on request" | An internal build is signed, then its `publish` job stops at "Check the environment", before it uploads anything |
| The internal publisher | A service account that may write `desktop/internal/` only, and that the identity provider lets sign in only from `release-internal` | The upload fails, and nothing is published |
| The earlier internal pipeline | Off | Two pipelines write `desktop/internal/` |
| Repository variable `DESKTOP_INTERNAL_RELEASES` | `true`, set last | Requests for internal are refused, and the daily build does nothing |
| Ruleset "release tags" | Remove "restrict creations" | Only an admin pushes a tag, and a request stops at "Create the tag" in its `publish` job |
| `release` deployment branches | The branch `main` only, no tag | A run on a tag or another branch reads the signing secrets |
| The beta and stable publishers | The identity provider lets them sign in only from `release.yml` on `main`, in `release` | A beta or stable run, or a move back, is signed and then stops at "Sign in to the downloads bucket", before the tag and before it writes |
| Secret `RELEASE_SLACK_TOKEN` and variable `RELEASE_SLACK_CHANNEL_ID`, in `release` | A Slack app with `chat:write` only, invited to the release channel only, and that channel's id | A beta or stable run posts no notice, and says so. An internal build posts none |
| Reviewers of `release` | None | A release waits for a reviewer before its `release` job |
