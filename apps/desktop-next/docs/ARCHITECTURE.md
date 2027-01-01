# Architecture

This file describes Nexus Desktop, the Electron app in `apps/desktop-next`.
The same page runs in a normal browser: on the fake (`npm run dev:web`), and as the app part of the website ([WEB.md](WEB.md)).
[CONTRIBUTING.md](CONTRIBUTING.md) says how to add to it.

## 1. Processes

```text
main (Node)                    host (utility process, Node)              page (sandboxed, one per window)
windows, menus, links,         the token, sign-in, starting the          React, and the whole client of
folder picker, theme           engine, sockets, Gateway's REST API       the core protocol
        ▲                             ▲            ▲                             │
        │  app.* (IPC)                │ other calls│ frames, one port            │
        └─────────────────────────────┴────────────┴──── preload (window.nexus) ─┘
```

- **main** owns the OS and nothing else. It never talks to Gateway.
- **host** owns each secret and each socket. It outlives a window that reloads or crashes.
  It also holds the token of a connected Claude plan: [src/host/plans/README.md](../src/host/plans/README.md) says where that goes. The page asks `models/plans.ts`.
- **page** has no Node, no token and no socket. It loads from `app://nexus/`.
- The **engine** (`nexus-host`, or the installed app's program in `service` mode) runs local sessions, in a home of this app's own (`src/host/paths.ts`). It outlives the app. After an app update the older engine works on until it may go (`src/host/engineUpdate.ts`): no turn, no open question, no busy terminal, a quiet minute, and its own yes (`host_reserve`). A change that meets an engine on its way out waits in the page and goes to the next one with the same key (`src/shared/engineUpdate.ts`). Only the person's Update now ends running work. On Windows and in an AppImage it runs from a copy in its data folder (`src/host/engineProgram.ts`), since an update there takes the app's own files away. Cloud sessions run behind Gateway.
- **An administrator can allow no sessions on this computer** (`AllowLocalCache` off, `src/main/policy.ts`). Main tells the host, which starts nothing here before it knows. Then `LocalService` starts no engine and brings nothing over from the installed app, its state is `not-allowed` until the next start of the app, and what is on the disk stays. An engine from before that still works is used by nobody and goes when it is done. The page turns off its powers `localEngine`, `folderPicker` and `withoutAccount`, so it is as on the website. The older GPUI app keeps such sessions in memory instead; our engine cannot. `npm run upgrade:check` proves it on the real engine of each system, and `dev/core-not-allowed.ts` in the whole app on Linux, with a made-up policy (`NEXUS_ELECTRON_POLICY`) that an installed app does not read.
- **Two people can use one computer login.** The engine shows each person of an organization their own sessions and schedules, and one that names nobody to the whole organization. It asks Gateway whose a sign-in is. Until it knows, both lists say `personUnknown`: some can be missing, so nothing here says "none" or takes one for deleted. `npm run sign-in:check` proves it with two made-up people, `dev/core-two-people.ts` does in the app's window, and `npm run upgrade:check` before and after an update.
- **The engine's store of sign-ins and keys can stop opening** (`store_unreadable`), as when Windows gives the person new keys. The app asks once whether to start fresh (`src/renderer/src/models/freshStore.ts`), and the MCP settings offer it too. Only a yes makes a new store, and the old file stays on the disk.
- **The sessions of the older GPUI app** (`xyz.nexus.desktop`) are in ours before our engine starts (`src/host/carry`, in a worker). It opens that app's store through SQLite for reading only, also while that app runs, and writes nothing in its folder; at most SQLite leaves an empty `-wal` and `-shm` file beside a store that nobody has open. These two go away when that app next closes. A folder that nobody can write to is read as well. A store of an older version comes over with what the engine puts for the missing columns. One with a layout it does not know is left alone, and the log says why. Sessions of every organization come over, and the engine shows only those of the one that is signed in.
  - *What comes*: projects, sessions, transcripts, files of messages, names, pins, archived. *What does not*, while both apps are there: sign-ins, tokens, trust in folders, hooks, connectors, schedules, waiting messages, full access (such a session asks first), and sessions of agents that were added by hand.
  - *How*: one step per session, newest first, so a stop halfway goes on at the next start. The start waits 1.5 s at most; the rest comes while the person works. Each start brings what is new there, but never to a session that went on here.
  - *A session gets an id of its own*, made from the old one. Going on with it branches the agent's conversation, so the old one stays as it was. An agent that keeps no conversation of its own in the person's folder is told the latest part of what was said.
  - *Its worktree is the other app's*: the store says `borrowed`, and `removed` for an engine that does not know that word. Such an engine only lets it be read, and Delete takes neither folder nor branch. Its saved points (git refs) get second names under the new id; the old names stay. A Mac asks the person before a program reads in Documents, Desktop, Downloads, iCloud Drive or another disk: points of a repository there wait until the person opens a session that works in it (`src/host/carry/points.ts`).
  - *The table `electron_carried`* in our store is the list: the old id, ours, that app's folder, the borrowed folder, whether the person went on with it here, and what the old store knows of its origin (`ran_as`, `ran_person`, `synced_person`; only kept, never shown, logged or sent). The real update needs it.
  - *After an update that replaced the installed app*, its folders become the sessions' own (`src/host/carry/own.ts`, the engine's `ownSessionWorktrees`), and Delete asks about them as about every other. There is no way back, so three things must be true: the release wrote `replaces` into the app's own `package.json`, which only a signed release with the installed app's id gets (`electron-builder.release.cjs`); that app's program is in none of its places (`installedAppThere`; a place that cannot be looked at counts as there); and nothing was done in it since the first folder became ours. Otherwise nothing is called and the folders stay borrowed. While the older app or its service still runs, the engine refuses. Nobody stops it: the next time that this app meets its engine, it asks again. Used again later, the older app gets its folders back at the next start of our engine. `dev/core-own-folders.ts` proves it on the real engine.
- **Taking the older app's place.** A release can be made as the next version of the installed app (`NEXUS_PLACE=installed` in `electron-builder.release.cjs`): its id, its file names and its place, so that app's own updater installs it. Such a build knows itself by `replaces` in its `package.json`. In its first starts it brings what a build beside the older app leaves alone. It reads that app's folders and writes there in one case: a second copy of that app is on this computer. Then the schedules that came over are turned off in its store, so that none runs twice. It also ends that app's background service and takes away its own start at login. Installing the older app again brings its sessions, settings and sign-in back as they were; schedules that were turned off are turned on again by hand.
  - *Its name* is Nexus wherever a person reads it (`src/main/names.ts`). Its folders keep the names of the app beside the installed one (`Nexus Electron`, `xyz.nexus.desktop-electron`, `~/nexus-electron`), so somebody who has both has one home: one engine, each session once, and one of the two apps open at a time. Opening the other one shows the window that is there.
  - *On a Mac each of the two* has its own key in the Keychain and its own sealed files, since the system would ask for a password before one app reads the other's. The one in the place takes the older app's sign-in; the other keeps its own.
  - *First the older app's background service ends* (`src/host/carry/takeOver.ts`), so that no schedule runs in both apps. The app itself is gone by then: its updater replaced it.
  - *Then come* the settings, the sign-in, the connectors with their addresses, the schedules, the messages that wait, and the sessions of agents that were added by hand, for reading (`src/host/carry/rest.ts`). Each comes once: what the person removes here stays away.
  - *The sign-in* is read from the older app's own item in the credential store, by main and through the older app's way in (`src/main/earlier.ts`). Only this build does that. On a Mac the system asks nothing, because the id and the team are the same.
  - *Agents that the update stopped* are listed in a card with one button, "Continue". The app sends nothing by itself.
  - *What does not come*: trust in folders, approvals of plugins and added agents, further plan accounts, full access, settings of SSH and cloud machines. Each asks again when it is needed.
  - `scripts/switch.mjs` proves it on each system, from a published package of the older app (`.github/workflows/desktop-next-switch.yml`).
- **A Gateway without the core protocol** (503 `core_socket_off`, or the same code for one organization) still has the
  person's sessions. The host process then answers the page's `cloud` connection itself, from Gateway's REST calls
  (`src/shared/cloud-read`): the list, the transcripts, and the chats with no project. It deletes a session where
  Gateway says `canDelete`, refuses every other change with `cloud_read_only`, and makes only `GET` calls besides.
  The page is told by `cloud.off`: the message box is closed, the menu keeps what changes nothing and that Delete, and
  no session starts in the cloud. All windows and the news watch hear "off" from one dial, and nothing dials that
  Gateway again for an hour (`Cloud` in `src/host/cloud.ts`; the news watch then asks once for all). The first real
  answer puts the socket back. The reads are few: the list each minute (30 s while a session works), an open session
  each minute (15 s while it works), and nothing while the window is hidden. On the website there is no such stand-in.
  Both speak the core protocol ([CORE-PROTOCOL.md](CORE-PROTOCOL.md)). Files, git and terminals come from it too, so this app has no `node-pty`.

## 2. How the page reaches the world

There is one door: `services/platform`.

There is one gate for calls to Nexus: `Gateway.pass` in `src/shared/gateway.ts`. With nobody signed in nothing goes out but the sign-in (`GET /` says which kind the server has) and the notices for this build, and each connection of the core protocol to Nexus is refused before it opens (`src/host/core.ts`, and `forSomebody` in the browser). `src/shared/gateway.test.ts` tries every REST call, and a picture with `alone: true` fails on any call that it hears.

| Need | Goes through |
| --- | --- |
| Sessions, sends, prompts, starts, files, changes, git, terminals | `core('local' \| 'cloud')`, the shared client. In Electron over a `MessagePort`, in a browser over a WebSocket. |
| Sessions with Nexus, the person's own agent | `core('nexus')`: the same client. The host turns the agent service into a core server with `src/shared/nexus-agent` |
| What the protocol has no words for: settings, billing, catalog | `call('<domain>.<verb>')`. One file per domain in `src/shared/rest`, which runs in the host or in the browser. |
| The OS, sign-in, the engine's state | `call('app.…' \| 'auth.…' \| 'local.…')`, typed in `src/shared/contract`. |
| Speech: sound out, words back | `platform().speech(tell)`, and the microphone in `services/microphone.ts`. See "Dictation and voice" below. |
| What only a desktop can do | `platform().has.<power>` |

There is no version 1 of the protocol in the app.

## 3. The renderer's layers

A layer imports only from those below it. ESLint checks it.

```text
app/        the frame: sidebar, main view, side pane, overlay, shortcuts
features/   one folder per area. Each registers itself. Others import only its index.ts
models/     state with one owner: account, navigation, sessions, settings, drafts, pane, overlay, notices, registry
services/   the platform, the core client, the query client, storage
ui/         tokens and primitives. No app state
lib/        pure helpers
```

`main.tsx` loads every `features/*/register.ts`. They add routes, side-pane tools, commands with shortcuts, menu items, overlays, slots and tool bodies to `models/registry`. The pages of the settings are in `features/*/settingsPages.ts`, which load after the start.
The app draws what is registered, so features do not meet in a shared file.
The window lays out two parts that are not in the side pane: the terminal panel (`features/terminal`) and the IDE (`features/ide`). Both take a *place*: a session's id, or `project:<id>` for a project's folder before its first session (`models/workbench/place.ts`). `inSession` sends a project's few calls to the host (`src/host/project`).
What the core has no word for about a file on this computer (blame, language servers, AI suggestions) is `src/host/code`. The page names a place and a path; the host finds the folder and refuses a file outside of it.
Views load on first use (`part(() => import(…))`) and are fetched ahead when the app is idle.
One that does not come leaves its own place empty and is tried again. A page or a whole view says so instead, and its "Try again" loads the page anew: Chromium asks for a failed file only once in a page. What must be there without a network, such as the offline strip, is no `part`.
Two are in the first load. The palette, because keys typed right after Ctrl+K must not be lost. New session, because it is the first screen: as a part it came in some 40 small files, after the first one had run.
In a browser, the REST calls that the first screen makes are in `src/shared/rest/first.ts`. The others come with the first use, or when the app is idle.

## 4. State

| Kind | Home |
| --- | --- |
| Live sessions | `models/sessions`. The core's `SessionStore` takes events. Streamed text goes out once per frame. Views read `useLive(id, selector)`. |
| Lists | `models/sessions/lists.ts` holds both servers' watches. `src/shared/view-models` groups, sorts and labels them. |
| Server data over REST, and reads such as git | TanStack Query |
| What this device keeps for a person | `kept(name)` in `models/kept.ts`: drafts, unsent messages, the sidebar's arrangement, the open pane, terminal layouts, watches, the saved list |
| App state of a person | `scopedStore`: starts over when the person or organization changes |
| App state of the device | `deviceStore`: true whoever is signed in, such as the look, the shortcuts and the route |
| One view's own | Component state |

- `timeline.ts` turns events into rows. A row that did not change stays the same object, and does not draw again.
- **A session is there from the press of Send** (`models/sessions/starts.ts`). Until its server names it, it has an id of its own (`new_…`), a row in the sidebar and the session's page. `features/home/begin.ts` opens the page, `run.ts` does the start. When the real id comes, `swapParam` changes it in the address and the history, and `viewOf` answers the same key for both, so nothing is drawn anew and the message box keeps its cursor. **Code that asks a server about a session leaves out one that `isStart`**, and a list keyed by session uses `viewOf`. What a person must answer first is asked on New session, before `begin`.
- **A session opens with its last 200 events**, whatever its length (`older.ts`). It begins at a turn whose events are about nothing older, and with enough rows to fill the window; else in the middle of the last turn, at the agent's words, by the same two rules; else it reads further back first. A turn that is here in part says no tokens and no sources: they come with its beginning. While the person looks at it, the older parts come in above, up to 4,000 events; from there on they come as the person goes up, 60,000 px before the top.
- `from` says how many events are not in `rows`. **What counts or searches the whole session uses `useWhole`, and says nothing until it is `whole`**; what looks for one thing uses `readBack(session, enough)`. Never tell the person a number that is worked out from a part.
- **The session under the pointer is read ahead** (`readAhead`): after 150 ms on its row in the sidebar, or at the press. One at a time, let go when the pointer leaves, and never in place of one that is kept. It reads what is stored, so it wakes no cloud machine, and it does not mark the session as read. A conversation with Nexus is left out: its service takes a look as read.
- An older part is read with a watch of its own that ends once it has it: one call for a part of any size, and it goes on by itself after a lost connection. `listSessionEvents` gives 100 events, and a server takes 300 calls a minute, the person's messages among them.
- **A part that comes while nobody looks, or before the first picture of a view that opens or comes back, waits**: the older rows come in above it two frames later. A view that comes back is the kept one, in the next picture. The list keeps its place only while it is in the page, so the transcript gives it its place before the first draw; without that it draws rows from somewhere else first.
- **The first picture comes before all other work.** While a session opens, no part of the app loads (`holdParts` in `models/registry`; work for an idle moment asks `idle()` there), and the rows above the window are drawn after it. Code that runs for the first time takes about three times as long, so `features/session/warm.tsx` draws a few answers out of sight while the app is idle.
- When a part comes, the rows are read again from its first event, and each row that says the same stays the same object. A server that does not say how long a session is gives all of it, as before.
- The transcript is virtual: 1,000 rows are about 20 in the page.
- A row that was not drawn yet has a height guessed from its words (`features/session/height.ts`), and a session that was open keeps its measured ones. A new kind of row, or new spacing in `ui/prose.css`: change the guess too. `npm run long heights` compares both.
- The list sets its own height and where its rows stand, in the same frame as it measures them (`directDomUpdates`). Do not set `transform` or `height` on them in JSX.
- Rows are drawn ahead by distance, and further ahead the faster it scrolls, so there is no empty strip. Rows with selected words stay in the page.
- `src/shared/view-models` is a TypeScript port of the Rust crate `nexus-view-models`, and plays the crate's own fixtures.

**A fact is asked for once.** One query key for it, and where several keys or a host handler need the same answer from Gateway, `rest.shared(path)`: who the person is, the organization's settings and its repositories are read by that only. `npm run check` opens every page and fails when one asks for the same thing twice (`dev/site/load.ts`).

Lint refuses zustand's own `create` in `models` and `features`, so each store says which of the three it is.

### What this device keeps

`models/kept.ts` is its one owner. Where: `kept/<Gateway, person, organization>/<name>/<entry>`, one key of the storage for each entry.

- A change writes its own entry only, so two windows (on the web, two tabs) never write over each other. Each hears at once what another changed.
- The person is Gateway's id for them. While nobody is known, entries stay in memory. The host remembers whose token it holds, so an offline start knows too.
- `words: true`: the person's own unsent words. They are written when typing pauses, and only where an administrator allows it (`AllowLocalCache`).
- `session`: which session an entry is about. Once every server gave its whole list, entries about a session in none of them go.
- Never a token, and no message text but the person's own unsent words.

### Changing something on a server

`models/change.ts` is the one way: `ask(server, name, args)`, or `inSession(session, name, args)`. Nobody makes an `idempotencyKey` by hand.

- The core client sends a call again by itself when the connection drops, for 30 seconds.
- A server takes so many calls, subscriptions and connections of one person, in all of their tabs together. A call it refuses with `rate_limited` waits in one line and goes again unchanged, as late as the server says, for up to three minutes (`src/renderer/src/services/limits.ts`). Subscriptions and connections do the same in the shared client. After four seconds a line says so, and it goes by itself.
- What was on its way when the person pressed Stop goes nowhere by itself after that. Without an answer it is paused, also in a new page, and goes with its old key when the person says. Quitting with "Stop them" is a Stop of each session: every window holds its messages first (`app.desktop.stopping`), and then the host stops the agents.
- After that nobody knows whether it happened (`unanswered(error)`). That is not "failed": the person reads "No answer yet".
- What makes something new (`MAKES`: a start, a send, a terminal, a pull request) then keeps its key on this device. The same thing asked again within the hour is the same thing: from another view, after a reload, after a quit. Something else, or the same after an answer, has a new key.
- What says how something should be (rename, stop, hold) has a new key each time: again does no harm, and an old answer could be out of date.

A message goes through `models/sessions/outbox.ts`. It is on this device before it leaves, and until the session has it.

| State | What it means | What the person can do |
| --- | --- | --- |
| `held` | An earlier one of the session has no answer yet, or was refused, so this one has not left the device. It stands in the list over the message box and goes by itself, in order, once nothing before it is open. After a Stop it is `paused`: it goes after the next message the person sends, or with Send now | Send now, Edit, Remove |
| `sending` | On its way. After a reload it goes again, with its key | Wait |
| `sent` | The server took it. Its event takes its place in the transcript | - |
| `unanswered` | Nobody knows. It goes again with its key after the next connection, for ten minutes | Try again (the same message), Discard |
| `failed` | The server refused it | Try again (a new message), Edit, Discard |

Changing a sent message and "Ask again" are one such message too, with the cut before it: the new words are safe before the old ones go.

## 5. Navigation, overlays, shortcuts

- A route is a typed name with params, and has a path. `navigate(name, params)` is the only way to move. The journal gives back and forward.
- A route with `keep` stays in the page after the person leaves it, hidden (`app/Views.tsx`). Sessions have it. What it returns runs when the page lets go of it. Two views can then hold the same element, so look for one in the view that is shown: `messageBox()`, or `:not([inert] *)` in a selector.
- One overlay at a time (`models/overlay.ts`). Menus and popovers take care of themselves, on Radix.
- `app/keymap.ts` listens once for the window. A command whose `when()` is false lets the key through.

### Channels notifications

Each window follows the same feed of messages. Channels selects recent direct messages and mentions after it checks mutes.
On desktop, the main process checks the active conversation and handles each message ID once across windows.
It sends one window the popup or asks it to play the sound when the system shows a banner.
In a browser, a hidden tab uses system notifications only if the person enabled them.
Open takes the person to the message, including its thread.

The board confirms a send before the app plays the tap. Automatic retries stay silent.
Settings → Appearance → Sounds controls both sounds. Reduce motion silences them.

### Channels profiles

Hovering over a name or photo opens a preview and leaves the cursor in the message box.
Selecting a person opens a panel in the conversation. The thread stays mounted so its draft survives.
The preview uses the cached photo. Only the panel asks for the original.
Both views match people by their Nexus user ID. Only your own profile shows local time and notification settings.

## 6. Look

- `ui/tokens.css` is the only place for colours and sizes. A colour is one `light-dark()` value, so any part of the page can show either theme.
- Text 12, 13, 14, 16, 20, 24. Radius 6, 10, 14, round. A 4 px grid. Motion 120, 200, 280 ms.
- Primitives are in `ui/`. `/gallery` shows them in both themes.
- Code is coloured in a worker (`ui/highlight.worker.ts`), so it never holds up typing.

## 7. Security

- Every window: `sandbox`, `contextIsolation`, no Node. Page navigation and new windows are refused, links open in the browser.
- A strict CSP on `app://`: scripts only from the app, no connections out of the page.
- The bridge puts the token in the hello. A page never hears it, and a test checks that.
- Fuses in the package: no `RUN_AS_NODE`, no `NODE_OPTIONS`, no inspector, only from the checked asar.
- Only the app's own pages, in their main frame, may call main (`surfaceOf` in `src/main/security.ts`). Each kind of window has its own list: the app, Ask Nexus and a detached Browser.
- Links leave through one function, `openOutside`: `http`, `https` and `mailto`, nothing else.
- Permissions are refused, except copying text, and the microphone while the person dictates or is in a call (`src/main/microphone.ts`): sound only, only in the app's own pages, only from the press until it stops. Downloads are refused.
- A page loads no picture of the web itself: a text could send data out in its address. A picture in a text is a button that names its host (`ui/Picture.tsx`), and loads on a press. Avatars, logos and website icons come through `src/main/pictures.ts` too, without cookies.
- One rule is wide on purpose: `frame-src https:` for artifacts, each in a sandboxed frame.
- A `nexus://` link never sends, installs or saves by itself (`features/links/match.ts`, `src/main/links.ts`).
- The agent sandbox is the engine's (`NEXUS_DESKTOP_AGENT_SANDBOX`, off unless the person turns it on). The app says which of its own folders to close with `--close` (`closedToAgents` in `src/host/paths.ts`): the one with the sign-in, and Electron's own with the Browser's cookies. A new file with a secret goes into one of these two, and never into the engine's folder, where agents work. `dev/core-sandbox.ts` proves it on the real engine.
- Signing in opens the browser, and the answer comes to a one-time address on 127.0.0.1 that the host listens on (`src/host/browserSignIn.ts`: a code with PKCE). It does so only when the server's `GET /` says `desktopSignIn`; without it the person types a code in the browser.
- On a Mac the app has one item in the Keychain: the key that Chromium makes for the Browser's cookies. The sign-in and the plans' tokens are in files that this key seals (`src/host/sealed.ts`), in the closed folder. The system asks for a password when a program with another signature wants an item, so each item more is a question more. It is read once in a run, and a Deny holds until the app is opened again. A release and an unsigned build have a key each (`src/main/index.ts`). `scripts/prompts.mjs` counts the questions on a real Mac.
- On Windows, with the sandbox on, the sign-in is in a sealed file in that closed folder (`src/host/tokens.ts`).
- Only a release updates itself: `electron-builder.release.cjs` writes its feed into the app, and any other build has none (`src/main/updateSource.ts`). An update needs the checksum of the feed, and our signature: a Mac compares it with the app's own. On Windows and Linux the app checks our updater signature over the version, the name and the hash (`src/main/signature.ts`), before every install, and deletes a download without it. A `.deb` only tells of the new version, since the system asks for a password to install one. See [RELEASE.md](RELEASE.md).
- `NEXUS_ELECTRON_ENGINE_URL`, which points the app at a fake engine, does nothing in a packaged app.

### Error reports

An error that nothing handled in the page, in main or in the host goes from the desktop app to
`POST /v1/diagnostics/reports`. A browser says less, in fixed words, to `POST /v1/diagnostics/errors`, as the website
does (`src/shared/clientError.ts`). `src/shared/errorReport.ts` is the whole list of what is in one, and its test plants
a person's words, files and tokens in an error and looks for them. The page alone sends (`models/errors`): main and the
host hand theirs to a window. It asks the organization's lock (`crashReports`) each time and the person's switch in
Settings, Privacy. In a browser that is the website's own (`nexus.errorReports`), on when nobody chose. The desktop app
has two, one for crashes and one for other errors, both off until the person turns them on: while off, the app asks
after a crash and sends nothing by itself. A yes given in the older GPUI app (`src/main/earlierChoice.ts`) was to
crashes, so it turns on the first alone. In a browser the one switch covers one more thing: that the person uses the
app, at most once a minute, by the website's rules (`models/activity.ts`, `src/shared/activity.ts`,
`POST /v1/diagnostics/heartbeat`). The desktop app never tells that. Only signed in, the same error once in six hours,
at most ten in an hour.

### The Browser

- A website is a `WebContentsView` in main, in a partition of its own: no preload, no app session, no permissions, no client certificates.
- The page only reports a rect. Main lays the view over it, and swaps it for a picture while a menu or dialog is open.
- An agent's tools go from the host to main, never through the page. `src/main/web/agent.ts` asks the person for one site (`yesSite` in `rules.ts` says what that is), in one tab or in the session's tabs, as they choose. Another site asks again, also after a redirect and in a new tab.
- It asks for each click that says it buys, and for each press of a button or link while a price or a payment field is on the page, in any language.
- No agent fills a password, card or ID field. The person types those.
- Pause holds the agent, Take over and Stop end its access. These controls are in the Browser tab only. No window shows over other apps.
- The scripts that read a website run in an isolated world. What they return is a website's word, and is checked.

### Dictation and voice

`features/dictation` writes what is said into a text box. `features/voice` is a call: each spoken turn is sent to the session as a message, and the answer is said as it comes. Both load on the first press.

- **The connection.** Gateway gives an address with a short-lived token (`POST /v1/chat/voice-token`), and the sound goes straight there. In the app the host process asks for it and holds the socket (`src/host/speech.ts`): the page gives sound through a port and gets words. In a browser the platform layer does the same, as the site has no other place for it. The address is in no store, log or error.
- **The microphone** has one listener in a window (`models/ears.ts`). Dictation mutes a call. The browser engine cancels Nexus's own voice from the speakers. The system's voice, which speaks when Gateway has none, is not cancelled, so words that repeat what Nexus says are dropped (`voice/spoken.ts`).
- **The rules of a call** are plain classes without React, sockets or clocks: `call.ts` (states and turns), `cards.ts` (what voice may answer), `relay.ts` and `stream.ts` (what is said of a turn), `notes.ts`, `speaker.ts`. `run.ts` joins them to the app.
- **What voice may never do.** With "Answer cards by voice" off, a card is only announced. With it on, voice says all of a command or edit from the request itself, never from its summary, and takes only a clear verb after that. What is not proved low risk needs Touch ID as well, and without Touch ID voice may only deny it. A plan, a private question, several questions, a request with hidden characters or one too long to say stays on the screen. An answer is bound to the request that was read back.
- **Proof**: `dev/voice.ts` runs both in Chromium and in the real window, with a sound file as the microphone and a made-up speech service that knows its sounds by their pitch (`dev/fake/speech.ts`).

### Remote control

A phone signed in to the same account starts and steers sessions on this computer. The engine does all of it (`crates/nexus-workbench/src/device_link`): the link that phones reach, the consent, the devices that may control the computer. The app gives it one thing and asks the person two things.

- **The device key.** The engine syncs as this computer only with its device key: an X25519 and an Ed25519 key in 64 bytes (`src/host/deviceKey.ts`). The host keeps it beside the sign-in, as `<gateway>#e2e-device` (`src/host/tokens.ts`), and hands it to the engine after each sign-in of the engine (`host_device_key`, only on the app's own connection). It never reaches the page. A release that took the place of the older GPUI app takes its key, so the person's devices still know this computer.
- **Joining the person's devices** (`src/host/remote.ts`). The computer registers its public keys by itself when Gateway trusts a sign-in alone, or when it is the person's first device. Otherwise Settings offers "Request approval", and a trusted device says yes. An engine without `host_device_key` makes the page say to update Nexus.
- **Approvals** (`crates/nexus-workbench/src/session_sync/device_setup.rs`, `host_device_*` calls, only on the app's own connection). Where the account wants devices approved, nothing reaches this computer until the person confirmed, by its code, the device that approved it. The page shows that code with "Confirm", and the Connection line says why instead of "Nexus can't be reached". The person approves a new phone by typing the code it shows. Where Gateway offers to vouch for signed-in devices, the person says yes once ("Trust signed-in devices"); until then each device needs approval. An app that took the place of the GPUI app reads that app's key store once per sign-in (`host_device_carry_approver`) and keeps only its confirmation of this computer's approver, and only when it is for the same person, the same device and the approver Gateway lists now, with keys that check.
- **The questions** (`features/remote-control`, its own row in Settings after This computer). The app never offers Remote control by itself. The person turns it on in Settings, or when their phone asks for it, and both places say what Nexus servers keep. A phone that asks to control the computer, and a phone that asks to turn Remote control on, are a dialog each. The window reads the engine every 3 s while the person looks at it, and once a minute otherwise.
- **A sign-out** first asks the engine to take this computer's yes back from Gateway, for at most 5 s (`beforeSignOut` in `src/host/auth.ts`).

## 8. Numbers

`npm run perf` measures the start, a scroll, a stream and typing, and `npm run perf save` keeps what your computer does. Between two runs of the same version a value can move by half on a busy computer. Compare runs, not apps.

The targets are a laptop's: a key within 50 ms at 95%, 60 frames a second in a scroll and a stream, and usable in under 2 s. `npm run perf engine` opens sessions of 20 and 800 rows on a real engine. Each pull request measures it, with 350 ms as the limit.

### What makes it slow

Each of these happened here, and was found in a profile, not by reading. The draws check in `npm run check` (`dev/draws.ts`) counts them, so load does not matter to it.

- **A view that reads more than it shows.** `useLive(id, (s) => s.rows)` draws on each token. Read `settled` for what does not stream, or one field. The message box, the sidebar and the side pane draw on no token at all.
- **A new array or object for the same content.** It makes everything below draw. A model keeps the old one while nothing in it changed (`models/sessions/live.ts`, `lists.ts`).
- **Work over all rows on each token.** Folding, marks and the crew's tree take the settled rows, and add what streams after.
- **A wrapper on each row.** Radix's tooltip was fourteen components on every icon button, half of all that a scroll drew. Now one label serves the whole window (`ui/Tooltip.tsx`). What only a hover needs is drawn after the row (`useAfterDraw`).
- **`toLocaleString` in a row.** It makes a formatter each time. Use `lib/format.ts`.
- **Reading the page after writing it.** `scrollHeight`, `getBoundingClientRect` and the like lay the whole page out again. The list has its own numbers.
- **Something that turns for minutes at the screen's rate.** Each tick draws the window again. An endless animation gets `steps()`, about 20 a second. And an `<svg>` that turns itself wakes the page 60 times a second, whatever its steps: `ui/Turning.tsx` turns a box around it, which the graphics side does alone.
- **A mask on a list that scrolls** draws all of it again on each frame. Fade its ends with gradients of the pane's colour.
- **A blur of the page's own while nothing is open.** On a Mac the window goes to the system in pieces, which it only moves. One `backdrop-filter` anywhere on the screen ends that (Chromium 156, `ca_layer_overlay.cc`), and the whole window is drawn as one picture for each frame. The message box had one, over a flat ground. On GitHub's Mac, medians of three rounds in turns on a see-through window: 31 late frames in a resize with it and 6 without, as on Opaque; the graphics process worked 429 and 181 ms a second. `floats` is for what a person opens. What stays over things that move lies on `bg-lid`. The draws check looks for it.
- **A `+` or a `~` after a bare element.** `li + li`, `h1 + *` and `* + p` have the engine style a whole list again for each row that comes into it, in any list of the app. Give what stands before it a class or an attribute, or ask `:not(:first-child)`.
- **All rows of a long list in the page.** With 2,000 sessions, "Show more" on a project drew 52,000 components. The sidebar's `Rows` keeps far blocks as empty boxes that still say which sessions they stand for.
- **All projects of a large account in the page.** With 60 projects each of the first lists that came in, and each click on Work, held the page for 100 to 180 ms of processor time. A project out of sight is an empty box of its height (`Group.tsx` in the sidebar), and it does not ask its server what a session there would start with.
- **A move that nobody sees.** When a list came in, all 60 projects slid to their new places. What arrives is there at once (`from` in `ui/AnimatedList.tsx`), and what is out of sight does not move (`settle`).
- **A part of an `<svg>` that turns.** The page is laid out on each tick of each such mark, 20 times a second for as long as an agent works. Turn the whole `<svg>`: the page is not laid out for that.
- **A width or height that animates** beside the transcript: it lays the transcript out on each frame. Change the room at once and slide the parts there with `transform` (`app/Shell.tsx`).
- **Work over a whole file in each row.** Every line of a diff sorted its hunk and asked for its colours. What rows share is made once, by a `WeakMap` on the thing itself (`features/changes/useTokens.ts`).
- **`select` on a list that grows at the front.** The query compares the old result with the new by place, so each item becomes a new object and draws again (`rootsOf` in `features/channels/board.ts`).
- **A PNG in the main process.** It holds every window: 0.3 s for a small photo page, over a second on a sharp screen. A model's picture is one JPEG of at most 1,600 points, in short steps (`main/web/picture.ts`).
- **The shell drawn a second time.** At a start it was drawn, thrown away and drawn again when the app learned who the person is. The draws check counts one sidebar for a start.
- **A list that is drawn in the task of its answer, all at once.** What is in the window comes first, and what is near it in turns with a share of a frame each (`Rows.tsx` in the sidebar). What a person scrolls or jumps to is there at once and never waits for a turn.
- **Measuring in the task that draws.** Places and sizes for a move are read in the next frame (`ui/AnimatedList.tsx`, `ui/Swap.tsx`), or the page is laid out twice in one task.
- **All rows ahead of a scroll in one frame.** They come 400 px a frame (`features/session/ahead.ts`); the rows on the screen are always drawn at once.
- **A large module in one piece.** The editor held the page for 63 ms when it loaded ahead. Its languages load first, on their own (`features/files/code/languages.ts`).
- **A file, or an answer from main, that the first draw waits for.** Main starts everything else in that time, so each one waits its turn. What each start needs is a plain import in `main.tsx`, main makes the window first, and the tray waits until the page has loaded.
- **A page that loads with the app.** Use `part(() => import(…))`: it loads when the app is idle. `'first'` is only for what a session shows as it opens, and `'session'` for what must be there in its first frame (the session's view waits for it). What asks the person for a yes is never a part: a request must not wait for a download. Files in `ui/`, `lib/` and a feature's `index.ts` count as free of effects (`vite.renderer.ts`): what nobody uses of them stays out, so they must do nothing that matters when they are only imported. The check has a limit for the size of the first load and of an open session.
- **A small page inside each card of a gallery.** The docs, sheets and whiteboards on the cards of Artifacts were up to 160 elements each, and their styles were half of a scroll. Each is drawn once into a picture now (`features/library/picture.ts`), and a card comes as its ground and its name, with the rest when there is time (`useAfterDraw`). `npm run shots library/speed` measures it on a page that gets a quarter of the processor.

- **Code that runs for the first time**, and what loads while a session opens. Both held up its first picture (`features/session/warm.tsx`, `holdParts`). What loads ahead also waits until the person has not typed, clicked or scrolled for 0.4 s (`idle`).

**Each long stop leaves a line in the app's log** (`logs/desktop.log`, `src/main/stoodStill.ts`). A clock ticks twice a second in the page, in main and in the host. When one comes over 2 s late, the line says which one, for how long, what it did (from a fixed list of our own words), how much processor time it had, and how busy the computer was. For the page also what its code and its layout took, and the longest piece by its place in our build. How to read it:

- Processor time near the length of the stop: our own work. The place says whose.
- Little processor time on a computer near 100% busy: the page waited for its turn.
- Little of both: it waited for something else, such as the disk or the system.
- `the page's picture`: the page ran, and what it drew did not reach the screen.

There is no text, name, path or address in it. It leaves out sleep, a locked screen, a window that no one can see and a question of the system that waits for the person. 60 lines in an hour at the most. `npm run perf` and `dev/core-long.ts` also keep a trace of a stop (`dev/slow.ts`).

**On somebody's own computer**: Help › Record Performance notes for 30 s, or until Help › Stop Recording, what each process of the app works on. Help › Record How Nexus Starts… does it for the first 20 s of a start. The file goes to Downloads and opens in ui.perfetto.dev. `src/main/recording-rules.ts` lists what may be in it: times, counts and the names of functions in our own build. Everything else is left out, and nothing is sent.

Over a limit? `DRAWS=1 npx tsx dev/draws.ts` lists what drew. Raise a limit only for something the person sees on that key or token, and say it in the commit.

## What nobody looks at

| Thing | While hidden | Closed |
| --- | --- | --- |
| A session's page | Its rows, their heights and the place in it stay, so a switch back is at once. It draws nothing: React takes its effects and watches away, and a session no one looks at takes in what its agent does without working out rows. The draws check counts both | Beyond the 3 last ones, or more than 6,000 elements in them together, or when the account changes (`app/Views.tsx`) |
| A terminal's screen (xterm, 10,000 lines) and its watch | Kept, so a switch back is at once | Beyond the 4 last looked at (`features/terminal/screens.ts`). The server sends its output again. The shell itself runs on until it is closed |
| The app's own hidden shell (`gh`, `git remote`) | - | As soon as its command ends, or after its time limit |
| The watch on a session's folder | - | When neither Changes nor Files of that session is on screen (`models/workbench/watch.ts`) |
| The console poll of the Browser | - | With its panel |
| A Browser tab | Taken out of the window, so Chromium slows it and draws nothing. It still runs: a server's page may keep its connection | When the person closes it, the session goes, or the account changes. **Not yet by age** (to do: keep the address and history, end the process after a while unseen, never while the agent may use it) |

## Decisions to reassess

- **Our own route store, not a router.** Few views, and routes must work as links and after a reload.
- **New words do not fade in.** With Streamdown's fade, a key took 170 ms while an answer streamed.
- **Shiki in our own worker**, not `@streamdown/code`: that one works on the page's thread and gives up on a slow line.
- **Pictures come from a built page**, not the dev server: thousands of small files took too long to load.
- Not chosen in code yet: CodeMirror 6 for files and diffs, xterm for terminals.
- **Ask Nexus closes at once** and its answer goes on.
- **With the app in front, news shows as a line in it**, not as a system notification.
- **First run is a card and up to three steps** (`features/onboarding`), on one drawn place that the camera moves through (`features/stage`). It is drawn in a worker, and only while something moves. What was skipped waits in the sidebar; the person menu runs it again. On the website it opens once, for somebody who just signed up (`onWeb.ts`): that it is over is with the server, so no other device begins it.
- **The first run ends in a session with Nexus** when the service can look for work (`find` in `/agent/intro`), else on New session. The app sends `/find` (`shared/nexus-agent/words.ts`); the service reads the connected places together and answers with what it saw and up to three offers, each a card (`session/components/Work.tsx`). An offer starts by its title, sent as the person's message. Nothing starts by itself, and what was not read is never shown as read.

### Project folders in the session list

On desktop, `models/sessions/join.ts` groups folders with a visible cloud project by an explicit link or an unambiguous GitHub remote. The sidebar and settings use that view. Session operations keep the original project and server. Removing a project leaves the folder and its sessions intact.

The project picker shows one row per joined project. The place menu remembers Local or Cloud per project on this computer. A single joined folder is used immediately. When several match, the first local start asks which one to use. Project settings can change or forget the choice without touching files.

When there is no folder, Local offers Download or Use a folder I have. The native picker checks the GitHub origin before adding a folder. Download asks the engine to prepare all repositories together in the home directory. A failed download keeps the draft. A busy folder offers a new worktree without changing the choice.
