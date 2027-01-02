# Privacy: what Nexus Desktop sends

This page lists everything the app sends over the network, and why.
Read it if you want to know what leaves your computer before you install or build the app.

The page describes the desktop app that Nexus releases today, built from `apps/desktop-next`.
Sections marked "older app" apply only to the earlier desktop app, built from `apps/desktop`.
That app gets no more releases. It keeps its settings in a folder named `nexus-desktop-gpui`.

## Summary

- The desktop app sends no usage data. It has no usage data setting.
- Crash reports and other error reports each have a setting. Both start off. After a crash, the app asks you.
  See [Error and crash reports](#error-and-crash-reports).
- An error report never contains your prompts, your code, model output, file names or paths.
  A crash report that you send after the app asks also holds the error's first line and your note.
- The app also talks to servers to do its work: to sign you in, run models and check for updates.
  Those calls are listed under [Network traffic the app needs](#network-traffic-the-app-needs).
- The older app can send usage data, but only after you turn it on. See [Usage data (older app)](#usage-data-older-app).
- An incognito session or chat keeps nothing after it closes. See [Incognito](#incognito).

## Who is responsible

Nexus Laboratories, Inc. decides how usage data is used. It is the controller of that data.
The [Nexus privacy policy](https://nexus.inc/legal/privacy) explains your other rights, how to complain to a
data protection authority, and how data is transferred to the United States.

## Error and crash reports

### Turn them on or off

While you are signed in, Settings › Privacy › Diagnostics has two switches:

- "Send crash reports": about crashes. When it is off, the app asks you after a crash.
  If you chose "Send crash and error reports" in the older app, the app keeps that choice until you change it here.
- "Send other error reports": about errors that do not crash the app. When it is off, the app sends none and does not ask.

Both switches start off, apart from a choice that carries over from the older app.
Your organization can lock both switches on or off. The app then uses the locked value in place of your choice.
A report goes only while you are signed in to Nexus Cloud. It goes with your account token.

### What an error report holds

The app sends each error report to `POST /v1/diagnostics/reports` on the Nexus Gateway.

| Field | Type | Example |
| --- | --- | --- |
| `kind` | `crash` when the app or one of its windows stopped, else `error` | `error` |
| `fatal` | true or false: whether the error ended the app or a window's page | `false` |
| `name` | a name from a fixed list, such as `TypeError`, or `PageStopped`. Any other name goes as `Error` | `TypeError` |
| `message` | one of the app's own fixed sentences, a system error code, an HTTP status, or empty. Never the error's own text | `Not a function` |
| `stack` | at most 32 places in the app's own build files. No function names, and no places outside the build | `["at index-Ab12.js:1:2345"]` |
| `occurredAt` | time (UTC) | `2026-11-24T14:03:11Z` |
| `appVersion`, `appBuild`, `platform`, `osVersion` | the app's version, its build if the version names one, your operating system, and its version (major and minor only) | `0.16.0`, `null`, `macos`, `15.1` |

For a window that stopped, `message` holds the reason that Electron gives and the exit code, for example `crashed 1`.
Its `stack` is empty.
Apart from a window that stopped, the app does not send an error that has no place in its own build files.
It sends the same error at most once in 6 hours, and at most 10 different errors in an hour.

### Crash reports

When the app or one of its windows stops, the app keeps a note of the first crash in that run.
It keeps no note when a window's process was killed or exited normally.
Later, while you are signed in, the app does one of these:

- "Send crash reports" on: the app sends the crash as an error report, as above, without asking.
- "Send crash reports" off: the app asks you. You can add a note, choose "Send report", or choose "Don't send".
  The app also asks when the crash has no place in its own build files.

A crash report that you send from that question goes to `POST /v1/diagnostics/feedback`:

| Field | Type | Example |
| --- | --- | --- |
| `category` | always `crash` | `crash` |
| `message` | your note, if you write one, at most 4,000 characters | `It crashed when I closed a tab` |
| `appVersion`, `appBuild`, `platform`, `osVersion` | as above | `0.16.0`, `null`, `macos`, `15.1` |
| `screen` | always empty | `null` |
| `crash.kind`, `crash.fatal` | always `crash` and `true` | `crash`, `true` |
| `crash.name` | the error's name, at most 200 characters. `page stopped` for a window that stopped | `TypeError` |
| `crash.message` | the first line of the error, at most 200 characters. Quoted text, web addresses, email addresses, paths and long tokens are replaced | `Cannot read properties of undefined (reading [quoted])` |
| `crash.stack` | always empty | `[]` |
| `crash.occurredAt` | time (UTC) | `2026-11-24T14:03:11Z` |
| `crash.appVersion`, `crash.appBuild`, `crash.platform`, `crash.osVersion` | as above | `0.16.0`, `null`, `macos`, `15.1` |

This report goes to our logging service.
It also goes to our team's messaging tool with your name, email address and organization.
That way we can contact you about it.
Error reports go to the same logging service. We keep crash reports for 30 days.
A crash report never holds prompts, model output, code or tokens. The note holds only what you type in it.

### Crash reports (older app)

When the older app crashes, it can send a crash report the next time it starts. A crash report is not usage data.
It has its own setting: Settings › Privacy › "Send crash and error reports".

- Setting off (the default): after a crash, the app asks you. You can add a note, send the report, or choose "Do not send".
- Setting on: the app sends the report without asking.
- An organization owner or admin can lock this setting on or off for members.
  The app uses the locked value in place of your choice.
- A report is sent only while you are signed in to Nexus Cloud. It goes with your account token.

| Field | Type | Example |
| --- | --- | --- |
| `category` | always `crash` | `crash` |
| `message` | your note, if you write one, at most 4,000 characters | `It crashed when I closed a tab` |
| `appVersion`, `platform`, `osVersion` | the app's version, your operating system, and its version (major and minor only) | `0.42.0`, `macos`, `15.1` |
| `crash.kind`, `crash.fatal` | always `crash` and `true` | `crash`, `true` |
| `crash.name` | the error's name, at most 120 characters | `panic` |
| `crash.message` | the first line of the error, at most 200 characters, with anything that looks like a secret removed | `index out of bounds` |
| `crash.stack` | a list with at most one place in the app's code, at most 300 characters. Empty when the place is outside the app's code | `["at panic (src/workspace/mod.rs:12:5)"]` |
| `crash.occurredAt` | time (UTC) | `2026-11-24T14:03:11Z` |
| `crash.appVersion`, `crash.platform`, `crash.osVersion` | as above | `0.42.0`, `macos`, `15.1` |
| `screen`, `appBuild`, `crash.appBuild` | always empty | `null` |

The report goes to our logging service. It also goes to our team's messaging tool with your name, email address and
organization, so we can contact you about it. We keep crash reports for 30 days.
A crash report never holds prompts, model output, code or tokens. The note holds only what you type in it.

## Usage data (older app)

The desktop app sends no usage data. This section applies only to the older app.
In the older app, builds from source send no usage data. Only official release builds can send it.

### Turn it on or off

- At first start, the app asks: "Help improve Nexus by sending usage data?" The buttons are "Send usage data" and "Don't send".
- Change your choice any time in Settings › Privacy › "Send usage data".
- Set `NEXUS_TELEMETRY=off` or `DO_NOT_TRACK=1` in the environment to turn it off.
  Either variable wins over the setting, and the app does not ask.
- When usage data is off, the app sends nothing from this section. It does not send an "opted out" event.

### The install ID

- When you turn usage data on, the app makes a random ID for this install, for example `3f1c9a2e-5b7d-4e1a-9c0f-2d8b6a4e7f13`.
- The ID is stored in the app's data folder. It is not made from your computer, your account or your hardware.
- The app never sends the install ID together with your account token. We do not link it to your account.
- The install ID is a pseudonym, not anonymous data. It lets us count one install across days.
- Settings › Privacy shows the ID, so you can quote it in a deletion request.
- When you turn usage data off, the app shows the ID one last time, with a button to copy it. Then it deletes the ID.
  If you turn usage data on again, you get a new ID.

### What the app sends: install data

One event, at most once a day, while usage data is on.

**`daily_active`**: this install was used today. It counts active installs and how many sign in to Nexus Cloud.

| Field | Type | Example | Why we need it |
| --- | --- | --- | --- |
| `install_id` | UUID | `3f1c9a2e-5b7d-4e1a-9c0f-2d8b6a4e7f13` | Counts one install once per day, and over time |
| `day` | date (UTC) | `2026-11-24` | The day the app was used. An event sent late still counts for the right day |
| `app_version` | string | `0.42.0` | Shows which versions are in use, and when to stop supporting old ones |
| `channel` | the release channel name | `stable` | Splits release channels |
| `os` | `macos`, `linux` or `windows` | `macos` | Shows which platforms to test and build first |
| `os_version` | major and minor only | `15.1` | The same, per OS version |
| `arch` | `arm64` or `x86_64` | `arm64` | The same, per CPU type |
| `modes` | list from a fixed set: `own_subscription`, `own_key`, `own_model`, `cloud` | `["own_subscription", "cloud"]` | How the app reaches models. `cloud` means you are signed in to Nexus Cloud today |

### What the app sends: diagnostics while signed in

When you are signed in to Nexus Cloud and usage data is on, the app also sends these events.
They go with your account token, so they are linked to your account. They are covered by the
[Nexus privacy policy](https://nexus.inc/legal/privacy).

**Activity**: at most once a minute, while you use the app.

| Field | Type | Example | Why we need it |
| --- | --- | --- | --- |
| `surface` | `code`, `chat`, `review`, `pages` or `other` | `code` | Which part of the app is in use |
| `app` | the app's name | `desktop-gpui` | Which app sent it |
| `appVersion`, `os`, `osVersion` | as above | `0.42.0`, `macos`, `15.1` | Splits activity by version and platform |

**Error count**: when something fails. Up to 20 a minute, sent once a minute.

| Field | Type | Example | Why we need it |
| --- | --- | --- | --- |
| `kind` | `crash`, `render`, `network`, `sign_in`, `update`, `agent`, `storage` or `other` | `network` | What kind of failure |
| `component` | a name from the app's code | `gateway` | Where in the app it failed |
| `code` | a name from the app's code | `timeout` | Which failure |
| `fatal` | true or false | `false` | Whether the app stopped |
| `occurredAt` | time (UTC) | `2026-11-24T14:03:11Z` | When it happened |
| `app` | the app's name | `desktop-gpui` | Which app sent it |
| `appVersion`, `os`, `osVersion` | as above | `0.42.0`, `macos`, `15.1` | Splits errors by version and platform |

An error count never contains an error message, a stack trace, a path, a URL or an email address.

**Page load failure**: when a shared page fails to load in the app.

| Field | Type | Example | Why we need it |
| --- | --- | --- | --- |
| `kind` | a name from the app's code | `timeout` | What failed |
| `status` | HTTP status, or empty | `502` | The server's answer |
| `host` | the page's host name | `abc123.nexususercontent.dev` | Which page server failed |
| `artifactId` | the shared page's ID | `art_7Hq2Lm9Xr4Tc` | Which page failed to load |
| `surface` | always `subdomain` | `subdomain` | How the page was loaded |
| `browser` | always `chrome`, the embedded browser | `chrome` | Which browser engine failed |
| `app`, `appVersion` | as above | `desktop-gpui`, `0.42.0` | Splits failures by app and version |

**Connected plan tier**: added to the start of a coding session.

| Field | Type | Example | Why we need it |
| --- | --- | --- | --- |
| `plan` | `free`, `pro`, `max`, `team`, `enterprise` or `unknown` | `max` | Which Claude or ChatGPT plan the agent runs on. Never the plan's account, email or raw name |

### What usage data never contains

- Prompts, messages, or anything you type.
- Model output.
- Code, file contents, file names or paths.
- Repository, branch, folder or project names.
- Web addresses you open in the app's browser.
- Terminal input or output.
- Your name, email address, account ID, computer name or operating system user name.
- API keys, tokens or passwords.

### Where it goes and how long we keep it

- The app sends usage data to `https://api.nexus.inc` over HTTPS.
- If you point the app at another Gateway with `NEXUS_URL`, the app does not send `daily_active` at all.
  The signed-in diagnostics go to that Gateway, like every other Gateway call. Its operator's terms apply to them.
- The server reads your IP address to answer the request. It does not store it with usage data.
- We keep each event for 90 days. After that we keep only totals, such as active installs per day, with no install ID.
- We do not sell usage data, and we do not share it with advertisers.
- We process usage data only with your consent. You can take it back at any time by turning usage data off.

### Your choices

- Turn usage data off at any time. Nothing more is sent from then on.
- To ask us to delete the events of an install, email <privacy@nexus.inc> with the install ID.

## Network traffic the app needs

These calls are how the app works. They are not usage data, and the usage data setting does not turn them off.

| What | Where it goes | When | What it sends | Can you turn it off? |
| --- | --- | --- | --- | --- |
| Update check | `downloads.nexus.inc` | At start, then about every 30 minutes | A request for the latest version. Your IP address is visible to the server | Turn off automatic updates in Settings. The app still checks once when the Gateway says your version was withdrawn. Builds from source have no updater |
| Update channel check | `api.nexus.inc` | With an update check, when you are signed in to Nexus Cloud | Your account token, to ask which update channel your account may use | Sign out, or turn off automatic updates |
| Sign-in | The Nexus Gateway | When you sign in | Your computer's name, so you can tell your devices apart | Only used if you sign in |
| Nexus Cloud | The Nexus Gateway | When you use Cloud | What the feature needs: your chat messages, attachments, and coding-session prompts and code when a run is billed through Cloud | Use your own subscription, key or model instead |
| Shared memory in a cloud session | Your cloud machine, through the Nexus Gateway's relay | When you start a cloud session while shared memory is on | A read-only copy of your shared notes and the repository's notes: at most 100 notes and 32 KiB of text. Never your personal notes. The machine keeps the copy until you archive the session, which deletes the machine | Turn off shared memory, or set the project's Memory to Off. An incognito session gets none |
| Cloud machine setup | Your cloud machine, through the Nexus Gateway's relay | When a cloud session or your bot's run starts on your Claude plan, and when its machine wakes. Only in the cases under [Cloud machine setup](#cloud-machine-setup). The older app: each time it connects to one of your cloud machines | Your Claude plan sign-in token, and the app's own setup for the agents. The older app also sends your GitHub token, your git name and email, and your own agent instructions and skills | Disconnect your Claude plan, or run the session on something else. In the older app, turn off Settings › Cloud › "Your instructions and skills" for those files |
| Coding session start and end | The Nexus Gateway | When a coding session starts and ends, while you are signed in | The agent, how the run is billed, the model, and when it started and ended | Sign out |
| Session sync and phone commands | The Nexus Gateway | While you are signed in. A device takes part only after you turn on Remote control on it | Your coding sessions. Nexus servers store your synced sessions, encrypted at rest and in transit, so any device you sign in on can show and control them. Nexus staff can't read them except to keep the service running or when the law requires it. Your organization can turn on end-to-end encryption, and then Nexus servers can't read them at all: each computer encrypts its sessions, and only the devices it trusts get the keys. Also sent: session IDs, sizes, times, your computer's name and what it can do | Do not turn on Remote control on a device, or sign out on it to withdraw. Your organization's policy can turn sync off. An incognito session never syncs |
| Presence | The Nexus Gateway | About every 30 seconds while a window is open and visible in a company organization | Whether you are chatting or idle | Turn off "Show when I'm online" in the Nexus web app's settings. You then appear offline, and we keep no time for you |
| Coding agents | The agent's own provider, for example Anthropic or OpenAI | When you run Claude Code or Codex | What the agent sends. That is between you and the provider, under their terms | Do not run the agent |
| Agent usage counts | The Nexus Gateway | When Claude Code or Codex runs on your own subscription while you are signed in | The agent's own usage export: token counts and timings. The app turns off its prompt and tool content | For Claude Code, set `NEXUS_CLAUDE_NO_USAGE=1`. Codex has no switch yet. An incognito session sends none |
| Assistant | The assistant service you set up | Only if you set an assistant service in Settings or with `NEXUS_AGENTS_API_URL`. Off by default | Your assistant chats and memory, and your password manager's index: login names, sites and a hint of at most four characters. Never a password or a card number | Leave the assistant service unset |
| Dictation and voice | AssemblyAI, a speech-to-text provider | Only while you dictate or are on a voice call | Your microphone audio | Do not use dictation or voice |
| Images in messages | The image's own server | When a message with an image is shown | A request for the image. Your IP address is visible to that server | No |
| Pull request status | GitHub or GitLab, through your `gh` or `glab` command | While a coding session watches a pull request | Your own credentials and the pull request's ID | Stop watching the pull request |
| Another Gateway | A Gateway you choose | When `NEXUS_URL` is set | Every Gateway call above goes there instead | Unset `NEXUS_URL` |

### Cloud machine setup

The app gives your Claude plan sign-in to the cloud machine of each of your own sessions on that plan.
When the Nexus server knows plan sign-ins, the app seals it to the machine's own key. Nexus servers carry it but cannot read it.

The app sends a setup call (`host_provision`) in place of the sealed sign-in in two cases:

- The Nexus server is older than plan sign-ins, and you started the session on this account, in this app.
- The server starts a run of your own bot on your Claude plan for this app.

The call goes when the session or run starts, and each time its machine wakes.
Only that session's or run's machine gets it.
The Nexus Gateway relays it over encrypted connections, but it is not end-to-end encrypted.

| Field | What it holds |
| --- | --- |
| `agentEnv` | The Claude plan sign-in token saved in the app |
| `github` | Always `null`. The app sends no GitHub token and no git name or email |
| `mcp` | The app's own browser tool setup for the agents. It holds nothing of yours |
| `instructions` | The app's own notes to the agents about the machine. It holds nothing of yours |
| `gitCredential` | Always `true`: the machine keeps any GitHub token off its disk |

The app does not send your own agent instructions or skills, or other plan accounts.

### Cloud machine setup (older app)

Each time the older app connects to one of your cloud machines, it sends the machine what its coding agents need.
Only your own machine gets it. Another sign-in's tokens never go.
The Nexus Gateway relays it over encrypted connections, but it is not end-to-end encrypted.

| Field | What it holds | When it goes |
| --- | --- | --- |
| `agentEnv` | The Claude plan sign-in token saved in the app. A machine with its own Claude account gets that account's token | When this computer has one |
| `planAccounts` | The extra Claude plan accounts you picked for sessions on this machine: each account's ID and sign-in token | When you pick or remove one |
| `github.token` | Your GitHub sign-in token, so `gh` and git work on the machine | When you signed in to GitHub in the app |
| `github.name`, `github.email` | `user.name` and `user.email` from your global git config | When they are set |
| `personal.agents` | Your own agent instructions and skills: `~/.claude/CLAUDE.md`, Codex's `AGENTS.md`, the files they import, and each agent's skills folder | On by default. Turn off Settings › Cloud › "Your instructions and skills". The next connect then removes the copy |
| `mcp` | The app's own browser tool setup for the agents. It holds nothing of yours | Always |
| `instructions` | The app's own notes to the agents about the machine. It holds nothing of yours | Always |
| `gitCredential` | `true` when the machine must keep your GitHub token off its disk | When that is on |

Files that your `CLAUDE.md` or `AGENTS.md` import with `@path` go too, up to three levels deep.
A file stays on this computer when it is not text, has a key or token in its text, or is over 256 KiB.
A hidden file, a file in a hidden folder, and a file whose name says it holds a key also stay here.
These rules apply to imported files and skills files alike.
Do not import such a file from your instructions: earlier versions of the older app copied it.
At most 2 MiB goes in all.
A Claude plan sign-in that the app keeps for a cloud session goes in a separate call.
The app seals it to the machine's own key, so the Gateway cannot read it.

## Incognito

An incognito session or chat keeps nothing after you close it.
Start one with the incognito switch at the top right, or press ⇧⌘P.

On this computer, an incognito coding session:

- does not sync, so no other device and no Nexus server gets it;
- reads and writes no shared memory, and gets no project notes from the cloud;
- sends no agent usage counts and no usage data about it;
- gets no title from a model, and keeps no draft;
- is deleted when you close it. The app overwrites its rows in the session store. If the app stops first, the next
  start deletes it.

While it is open, it is in the app's session store on this computer, as any session is.
It cannot be forked, handed off or given subsessions.
When its agent stops, it cannot go on: start a new one.
Coding session start and end still go to the Nexus Gateway while you are signed in, without your messages or code.

What each way of running a model keeps:

| How the model runs | What the agent keeps | What leaves this computer |
| --- | --- | --- |
| A local model through OpenCode | Nothing: its sessions go in a temporary folder that the app deletes | Nothing |
| Your own key | Claude Code and Codex keep no session history | Your prompts go to the model's provider, under its terms |
| Your own subscription | Claude Code runs with `--no-session-persistence` and no prompt history. Codex runs with its history off and an ephemeral thread | Your prompts go to Anthropic or OpenAI, under their terms. No usage counts go to Nexus |
| Nexus Cloud | Nothing | The coding run or chat goes through the Nexus Gateway, which does not store an incognito chat. The model's host can keep requests by its own terms. For a Nexus Cloud chat, the app offers only models whose host keeps no requests |

OpenCode on its own sign-in keeps its sessions where that sign-in is, so the app does not run it incognito.
Other agents keep their own history, so the app does not run them incognito.

## Questions

Email <privacy@nexus.inc>. For security problems, follow [SECURITY.md](SECURITY.md).
