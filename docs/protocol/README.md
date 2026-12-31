# The Nexus core protocol

This page specifies the wire contract between the Nexus engine and every app that shows or drives its sessions.
Read it to build a Nexus app, a third-party client, or a server that speaks the protocol.
It holds only what every client and every server must agree on.

Status: accepted as a draft, amended slice by slice.
Version 2 ships only when the checks in [Testing](#testing) pass on both servers.

## How this page changes

- This page merges as a draft. Nobody reviews it whole again.
- A review comment becomes one of two things.
  It is a change in the pull request of the slice that touches that section.
  Or it is a short amendment pull request that changes one rule and says why.
- Each slice's pull request updates the sections of this page that it changes.
- How a server or a client is built belongs to the people who build it.
  That covers internals, storage, buffer sizes, retry and timing values, and per-app behavior.
  They may change it without an amendment, as long as this contract holds.
- A server states its own limits and timings in its hello. This page names them, but does not fix their values.

## Overview

- Two servers speak the protocol. Gateway serves your account, your projects and your cloud sessions.
  The local engine (`nexus-host`) serves the sessions on its own computer.
- Gateway serves a local session only when its owner turned on [remote control](#remote-control) for that computer.
  Without it, a local session never leaves its computer through this protocol.
- For a cloud session, Gateway is a client of the cloud machine's engine. An app never connects to a cloud machine.
- A call has an `id` and gets one answer. A subscription streams pushes, tagged with its `sub`.
- A session's events are numbered by `seq`, from 1, with no gaps. An app resumes from its last `seq`.
- Streamed text arrives as deltas. Deltas are not stored. The final event replaces them.
- Errors are the objects that Gateway's REST API returns, with a stable `code`.

| Word | Meaning |
| --- | --- |
| Engine | The program that runs agent sessions and stores their events: `nexus-host`. |
| Session | One conversation with an agent, and its work. One engine owns it and is its only writer. |
| Event | A stored record in a session, such as a message, a tool call or the end of a turn. |
| Delta | Text that streams before its final event. It is never stored. |
| Turn | The agent's work on one message, from start to end. Each turn has an id. |
| Prompt | A question that waits on a person, such as an approval. It has a stable `requestId`. |
| Workspace | A session's folder on its engine: files, changes, git state and terminals. |

## Transport

- WebSocket (RFC 6455). One JSON object per text frame, in UTF-8.
- Gateway: `wss://<gateway host>/v1/core`.
- Local engine: the WebSocket on its private socket, `~/.nexus/host/run/host.sock` by default.
- The engine refuses an upgrade that carries an `Origin` header, so a web page cannot reach it.
- An app keeps one connection per server, and sends many calls on it at once.

## Messages

There are four shapes. The first frame each way is `hello`.

```json
{"id": 7, "call": "sendSessionMessage", "args": {"session": "cs_…", "text": "Run the tests"}}
{"id": 7, "ok": {"turn": "tu_…", "queued": false}}
{"id": 7, "error": {"type": "not_found", "code": "session_not_found", "message": "No session cs_…."}}
{"event": "sessionEvents", "sub": 3, "payload": {"session": "cs_…", "events": []}}
```

- The app picks `id`, a whole number unique on its connection. Answers can come back in any order.
- `args` and `ok` are objects. Missing `args` means `{}`.
- A push has no `id`. A push that belongs to a subscription carries its `sub`.
- A frame over `hello.limits.frameBytes` closes the connection with code 1009.
- Wire rules: ids are strings, and numbers stay below 2^53.
  Times are RFC 3339 strings in UTC. Enums are strings. Unions carry a `kind` tag.

Order is per resource. Calls from one connection about one resource run in the order sent.
Calls about different resources do not wait for each other.

| Resource | Calls that share one order |
| --- | --- |
| A session's commands | `sendSessionMessage`, `changeQueuedMessage`, `answerSessionPrompt`, `interruptSession`, `configureSession`, `rewindSession`, `stopSession`, `updateSession`, `finishSession`, `addSessionCard`, `compactSession`, `restoreSessionFiles`, `rewindSessionWithFiles`, `changeSessionWorktree`, `cancelSessionStart` and `deleteSession` |
| What a session's agent asks of the app | `answerSessionRequest` and `undoSessionAction` |
| The approvals of the person's own agents | `approveCustomAgent`, `declineCustomAgent` and `revokeCustomAgent` |
| A session's workspace changes | `writeSessionFile`, `deleteSessionFile` and `runSessionGit` |
| One terminal | `writeTerminal`, `resizeTerminal`, `changeTerminal` and `closeTerminal` |
| One upload | The chunks of one `uploadAttachment` |

- So `sendSessionMessage` followed by `interruptSession` does what it says.
  An interrupt never waits behind a slow `pull`.
- `changeTask` and `stopSessionSetup` of a session wait only for each other: they end what its other commands wait for.
- An app that watches a session gets the answer to its command before the pushes that the command caused.
  `answerUiRequest` keeps this order too. Some commands can wait for an agent or for git, so their pushes can come
  first: `sendSessionMessage`, `configureSession`, `rewindSession`, `rewindSessionWithFiles`, `startFromSession`,
  `finishSession`, and every one under `agentWork` but `stopSessionSetup`.
- `changePullRequest` and `mergePullRequest` of a session wait only for each other: they wait for the code host.
- A program that reads no keys can keep `writeTerminal` waiting. So `closeTerminal`, and `changeTerminal` with `stop`,
  can run before the calls sent before them. On the engine they wait 1 second first.
- Reads have no order. A read sees every change that answered before the read was sent.
- An app that watches the projects also gets the answer to its command first, then what the command changed.

## Hello and versions

The app sends its hello first:

```json
{"hello": {"protocol": 2, "token": "…", "client": {"name": "nexus-desktop-electron", "version": "0.42.0"}, "features": ["window", "secret"]}}
```

The server answers:

```json
{"hello": {
  "protocol": 2,
  "server": {"kind": "gateway", "version": "2026.12.21", "connection": "co_8f2a…"},
  "features": ["sessions", "account", "actions"],
  "limits": {"frameBytes": 1048576, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1000, "reconnectMaxMs": 30000},
  "auth": {"person": "…", "org": "…", "expiresAt": "2026-12-21T08:00:00Z"},
  "now": "2026-12-21T07:00:00Z"
}}
```

- `protocol` is the version of this message format. This page specifies version 2.
  Version 1 is the engine's older format, which the older GPUI desktop app speaks. The Electron app speaks version 2.
- A server that does not speak the app's version answers an error with code `protocol_unsupported`.
  The error carries the server's own hello, then the server closes.
- `features` names optional parts. A server sends a feature's messages only to an app that listed it.
  An app uses a server feature only when the server listed it.
- A server lists `workspace` and `terminals` when it offers those operations.
- `fullWorkspace`, `sharedCommands` and `commandHistory` name later additions to the two. A server without one ignores
  its arguments, so an app sends them only to a server that lists it.
- `sessionLifecycle` names later arguments of four commands. A server without it ignores them:
  - `stopSession` takes `restart`, and `deleteSession` takes `discardUncommitted`.
  - `configureSession` takes `expectedAgent`, `via`, `account` and `orchestration`.
  - `changeQueuedMessage` takes `attachments` with an `edit`.
- A server lists `relatedSessions` when it offers `startFromSession` and `finishSession`.
- A server lists `mergeBack` when `finishSession` `merge` also takes a session with no parent. Others refuse that.
- A server lists `cancelStart` when it offers `cancelSessionStart`.
- A server lists `sessionCards` when it offers `addSessionCard`.
- A server lists `sessionRequests` when it offers `answerSessionRequest` and `undoSessionAction`.
- A server lists `sessionDetails` when its lists of sessions take `details`. A server without it ignores the argument.
- A server lists `nestedSessions` when its lists of sessions take `within`. A server without it ignores the argument.
- A server lists `workspaceExtras` when it offers those operations. An app that finds it missing uses what it used before.
- A server lists `agentWork` when it offers the operations on the work of a session's agent.
- A server lists `pullRequests` when it offers `getPullRequest`, `changePullRequest` and `mergePullRequest`.
- A server lists `pullRequestWatch` when it offers `watchPullRequests` and `changePullRequestWatch`. Of the engines,
  only the service on a person's computer does.
- An engine lists `projectSettings` when it offers `getProjectSettings`, `updateProject` and `removeProject`.
- An engine lists `projectFiles` when it offers `searchProjectFiles`. See [A project's files before a session](#a-projects-files-before-a-session).
- An engine lists `cloudProjects` when `updateProject` takes `cloud`, and when it sends `cloud` in a project.
  An app sends `cloud` only to an engine that lists it. An older engine ignores the field, and a newer one
  that does not list it refuses the call.
- An engine lists `cloudClones` when it offers `cloneCloudProject`.
- An engine lists `folders` when it offers `listFolders`.
- An engine lists `sessionDirectory` when it offers `listSessionDirectory`. See [Sessions elsewhere](#sessions-elsewhere).
- A server lists `startNotes` when `createSession` takes `notes`. Another server ignores them.
- A server lists `planAttachments` when a cloud start on the person's own plan takes files.
  That start is Gateway's `POST /v1/sessions` with `payer: plan`. Its `attachments` are the ids that
  `uploadAttachment` answered with no `session`. An app sends them only to a server that lists the feature.
  Another server ignores them, so the session would start without its files.
- An engine lists `sharedMemory` when it offers `watchSharedMemory`, the operations on notes, and `sharedMemory` in the
  settings of a project. See [Shared memory](#shared-memory).
- A server lists `projects` when it offers `watchProjects`, sends the optional facts of a project and takes `archived` in
  `listProjects`. An engine that lists it also offers `cloneProject`.
- A server lists `noProject` when `resolveSessionStart` and `createSession` take an intent with no `project`.
- A server lists `planAccount` when a start takes `planAccount`. A server without it ignores the field, and the session
  runs on whatever account new sessions start on. So an app sends it only to a server that lists it.
- An engine lists `ownKey` when `configureSession` takes `via` without `agent`. See [Session rows](#session-rows).
- A server lists `machines` when it offers `watchMachines` and `changeMachine`.
- An engine lists `engineSettings` when it offers `getEngineSettings` and `updateEngineSettings`. It lists it only to an
  app on the same computer, and only when it knows where the person's settings are.
- An engine lists `ownWorktrees` when it offers `ownSessionWorktrees`, to the same app.
- An engine lists `mcpServers` when it offers `listMcpServers` and `changeMcpServer`, to the same app.
- An engine lists `keepSignIn` when `signInEngine` takes `keep` and it offers `signOutEngine`, to the same app.
- An engine lists `freshStore` when it offers `startFreshStore`, to the same app.
- An engine lists `signOutStopsAgents` when `signOutEngine`, and a `signInEngine` for another person, stop the agents
  that run on an account, to the same app.
- An engine lists `fixedGateway` when it was started with the one Gateway that it signs in to (`--gateway`), to the
  same app.
- An engine that an app runs as its service lists `engineUpdate` when it offers `watchEngineUpdate`, to an app on the
  same computer.
- An engine lists `sessionsByPerson` when it shows each person of an organization their own sessions. See
  [Whose sessions](#whose-sessions).
- An engine lists `schedulesByPerson` when it does the same for scheduled sessions.
- An engine lists `schedules` when it offers the operations on scheduled sessions.
- A server lists `agents` when it offers `watchAgents` and `checkAgents`.
- A server lists `agentAccounts` when it offers `signInAgent`, `continueAgentSignIn` and `changeAgent`.
- An engine lists `agentInstalls` when it offers `installAgent` and `cancelAgentInstall`. It lists it only to an app on
  the same computer, when that computer is the person's own.
- A server lists `deleteFile` when it offers `deleteSessionFile`.
- A server lists `rewindFiles` when it offers `rewindSessionWithFiles`.
- An engine lists `customAgents` when it can run the person's own agents and the app is on the same computer.
  The app lists it too, when it can show a person the whole review. Without that the engine refuses these calls.
- A server lists `chatSettings` when `sendSessionMessage` takes `team` and `webSearch` in a chat.
- A server lists `messageDelivery` when `sendSessionMessage` takes `delivery`: the message steers, or it waits.
- A server lists `queueHeldBy` when it keeps the waiting messages itself after a stop, a failure, a limit or a crash,
  and says in `heldBy` who holds each one.
- `server.kind` is `gateway` or `engine`. An engine's hello also names its `machine`.
- `connection` names this connection in the server's logs.
- `limits` holds every limit and timing that the server applies. Each name is in `protocol.json`.
- An engine speaks versions 1 and 2 on the same socket. Gateway serves only version 2.
- A hello never signs the engine in to an account, and never changes a server's identity or settings.
- For [remote control](#remote-control), the engine opens the connection to Gateway, and Gateway is the app.
  Gateway sends the first hello, with no `token`. The engine answers it as it answers any app.

## Sign-in and access

Gateway:

- The hello carries a Gateway token: the person's token, or a third-party OAuth access token
  ([guides/forks.md](../guides/forks.md)).
- A token never goes in a URL. The socket uses no cookies.
- Gateway accepts a browser's `Origin` only when the token's OAuth client allows that origin.
- `refreshAuth` puts a new token for the same person on a live connection.
  At `auth.expiresAt`, Gateway closes with code 4001.
- A connection's person never changes.
- In version 2, a third-party token gets `client_scope` for cloud sessions, as on the REST API today.

Local engine:

- The engine trusts the computer's own user. Only that user can read its socket and its token file.
- A Nexus app reads the token from that file and gets full access. The engine has no scopes in this version.
- A third-party app also reads the token, and names itself in its hello.
  The engine asks the person once, through an app that offers `consent`. The answer to the hello waits for the person.
  This guards against mistakes, not attacks.
- Signing the engine in is the internal operation `signInEngine`.
  It names Gateway, the person's token and the organization, and it changes no setting of the engine.
  Only an app on the same computer can call it. It has no `idempotencyKey`, so no token goes in the engine's store.
  An engine with no sign-in answers `engine_signed_out` to calls that need the account.
- After a start, an engine can need some time to learn whose sessions it shows. It can also have no sign-in at all.
  Until it knows, it shows only the sessions that name nobody. See [Whose sessions](#whose-sessions).
  Any other session that a call names gets `engine_signed_out`, also one that does not exist.
  Keep what you have of that session, and do not say that it was deleted.
- Send a `watch…` call that got `engine_signed_out` again until it works. Nexus's client libraries do.
  A subscription that ends because the person signed out has `access_revoked`, and does not come back by itself.
- An app can start the engine with `--gateway <address>`. The engine then signs in to no Gateway with another scheme, host
  or port, and answers `other_gateway`. Nothing changes then. To use another Gateway, the app starts the engine again.
- With the agent sandbox off, an agent runs as the person. It can then call `signInEngine` and `signOutEngine` too.
- With `keepSignIn`, `signInEngine` takes `keep`. Only an engine that was started with `--gateway` and `--settings` has it.
  The engine then saves the sign-in in the computer's credential store, and signs itself in with it when it starts.
  On Linux the store is the file beside the engine's settings.
  - Without `keep`, the token is in memory only. Each sign-in and `signOutEngine` also make the engine forget the one it
    kept, so an earlier account never comes back. The engine also forgets one that Gateway does not know any more
    (a 401 with the code `invalid_credential`).
  - `storeError` in the answer says what the store did not do, for the person. The sign-in or the sign-out still counts.
  - An app never writes into the engine's store. The engine shows no dialog for it.
- On Windows, the engine's store can be a file that only that person's Windows account opens. It can stop opening for good,
  such as after an administrator sets a new Windows password. The engine still starts then.
  - `listMcpServers` and `changeMcpServer` answer `store_unreadable` when they need the store. `signInEngine` still signs
    in, and has `storeErrorCode` beside its `storeError`.
  - With `freshStore`, the app then offers the person to start again, and calls `startFreshStore` on their yes. What the
    old file had is gone for Nexus: the person signs in and types the keys of their MCP servers and providers again. The
    engine keeps the old file under another name.
  - The engine sets no file aside that may still open. It answers `server_error` then, and the message says what to do.
    A store that opens stays as it is, and the answer is `ok`.
- With `signOutStopsAgents`, `signOutEngine` first stops every running or starting agent of a session that belongs to an
  account, with the processes of its run. So does a `signInEngine` whose `person` is not the one before.
  - The answer comes when they ended, or after 12 seconds. `stillRunning` then names the sessions whose agent did not end.
    The engine goes on trying to end them.
  - A sign-out always ends. After that wait, the engine has neither the account nor the sign-in that it kept, also when
    `stillRunning` names a session. No new turn or message starts on that account.
  - `person` is only a hint for whom to stop. It gives no right.
  - A turn that was cut ends as `interrupted`, with a notice whose `noticeKind` is `signedOut`. No later start or sign-in
    resumes it. Messages that wait stay for the person.
  - A session with no account goes on.
  - The same person in another organization gives the same `person`. The agents then go on with the sign-in they started
    with. An app that gives no `person` calls `signOutEngine` before it signs another person in.
- A Nexus app adds a folder as a project with the internal operation `addProject`.
  It sets `picked` only when the person chose the folder themselves. The engine then trusts the folder,
  but only when the app is on the same computer. A folder from another device is added and waits for the person's yes.
- With `projectSettings`, that app also reads a project with `getProjectSettings`, changes it with `updateProject` and
  takes it off the list with `removeProject`. An update keeps every field it leaves out, and a refused one changes
  nothing. The `setup` script runs in each new worktree of the project, as the person. The folder itself stays as it is.
- With `cloudProjects`, a folder can be the person's own copy of a project of their organization.
  - `cloud` in `updateProject` is the project's id at Gateway. A blank one takes the folder out of its project.
    The engine asks Gateway first, with the person's sign-in. It refuses a project that the person is not in.
  - A project has `cloud` only while the engine is signed in to the organization that the project belongs to.
  - A new agent in the folder gets the project's instructions from Gateway. A session that runs keeps what it has.
    With no connection, the agent gets the last instructions that this engine read, and the session says so.
  - The link gives no secrets: Gateway sends no secret's value to a person's computer. `missingSecrets` in
    `getProjectSettings` and `updateProject` names the project's own secrets, so an app can say what a session lacks.
    It leaves out the secrets that the whole organization shares: only a manager can list those.
  - The link runs no setup script of the organization on the person's computer.
- With `cloudClones`, that app also clones every repository of a project of the organization with `cloneCloudProject`.
  They go side by side in one folder with the project's name, in the folder that `into` names.
  - Follow it as a clone of `cloneProject`. `repositories` says where each one stands.
  - One that fails does not stop the others, and the clone ends as `failed`. The same call with a new key continues:
    it keeps the repositories that are there, and clones only the others.
  - It never deletes, moves or writes over anything that was there. When the folder holds anything else, it uses the
    next free name, such as `Website-2`.
  - What a crash left of an earlier clone goes away, when it has the engine's own marker and no clone uses it.
  - At the end the folder is a project with `cloud`. Its setup runs once: the script saved on this computer, else the
    Nexus default, and never a script of the organization. A setup that fails gives `setupError`, and the project stays.
- With `folders`, that app also shows the folders of the engine's computer with `listFolders`, for the person who looks
  for one to add. It reads names, branches and projects, and no file's content.
- With `projects`, that app also clones a repository into a new folder with `cloneProject`, and the clone becomes a project.
  The call answers when the clone starts. Follow the clone by its `id` in `watchProjects`, to `done` or `failed`.
  Credentials in the address are used for the clone, and no answer or push has them.
- With `engineSettings`, that app also reads the person's settings of the engine with `getEngineSettings`, and changes
  them with `updateEngineSettings`: subsessions, worktrees, hooks and conversations from other tools.
  - The apps on the computer share these settings. A change keeps every setting that the call leaves out, so no app loses
    a change of another one. An app reads them again when it shows them: the engine sends no push for a change.
  - The engine makes the whole change or none of it. `param` names the field that it refuses, such as
    `worktrees.branchPrefix`. The change applies to new sessions at once.
  - A hook is a shell command that runs as the person. So Gateway relays neither call, and an engine on a server or a
    cloud machine offers neither.
- With `mcpServers`, that app also shows the person's own MCP servers with `listMcpServers`, and changes one at a time
  with `changeMcpServer`.
  - The value of a secret goes to the computer's credential store. No answer has it: `saved` says that there is one. A
    `replace` with no value keeps the saved one, unless the server gets another name.
  - An agent gets the servers when it starts. A session that runs keeps the ones it has.
  - The list is in the same shared settings, with the same rules for other apps, for pushes and for who has these calls.
- With `schedules`, that app also keeps the scheduled sessions of the engine's computer.
  - A schedule is a prompt on a project. It starts a new session at its times, by its webhook or with `runSchedule`.
  - It runs only while Nexus, or its background service, is open on that computer.
    With `catchUp`, a time that passed while it was closed runs once later.
    On a person's own computer, its timed runs are for the person who last saved it or turned it on.
    If it has no such person, the first person to press Run now keeps it.
    While another person is signed in, a due run waits. `runs` says so once, as a skipped run with a `note`.
  - An agent has no token for these calls. A schedule that an agent adds with its own tool can wait for the person,
    and then has `waitsForPerson`.
  - `setScheduleWebhook` answers with a new token. No other answer or push has it.
    The call takes no `idempotencyKey`, so the token is in no kept answer.
  - A schedule with `newer` or `movedToBot` does not run here. The app can still turn it off, and delete a `newer` one.
- An engine that starts with no app connected reads the sign-in and settings the Nexus app saved on that computer.
  It only reads them. A sign-in from a connected app replaces it.
- A change of organization applies to new sessions only.

## Operations

Each operation has a level.
Stable follows the [deprecation policy](../openapi/DEPRECATION.md).
Beta can change with notice.
Internal is for Nexus apps only, and a third-party token gets `client_scope`.

A call that changes state takes `idempotencyKey` in `args`, a string the app makes.
The same key with the same arguments gets the first answer again.
The same key with other arguments gets `idempotency_key_reused`.
The `notes` of `createSession` do not count: with other notes, it is the same start, which keeps its first notes.
`note_changed` and `shared_memory_off` are no first answer: the same call with the same key runs again.

The Scope column names the OAuth scope that a third-party token needs.
A Nexus app's token carries the person's own permissions.
New with this protocol: `sessions.decide`, `actions.use` and `workspace.read`.

<!-- protocol.json: operations -->

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `ping` | Answers `{now}`. | both | none | stable |
| `refreshAuth` | Puts a new token on a live connection. | Gateway | none | stable |
| `unwatch` | Ends a subscription. | both | none | stable |
| `whoami` | The person and their current organization. | Gateway | none | stable |
| `listOrgs` | The person's organizations. | Gateway | `org.read` | stable |
| `listProjects` | The projects the person can see. | both | `projects.use` | stable |
| `watchProjects` | The projects the person can see, archived ones too, then each change. | both | `projects.use` | beta |
| `cloneProject` | Clones a repository on the engine's computer, and adds the clone as a project. It answers when the clone starts. | engine | none | internal |
| `cloneCloudProject` | Clones every repository of a project of the organization into one folder, and links the folder to the project. | engine | none | internal |
| `addProject` | Adds a folder on the engine's computer as a project. A folder that is one already gives that project. | engine | none | internal |
| `listFolders` | The folders in a folder of the engine's computer, for the person who looks for one to add as a project. | engine | none | internal |
| `getProjectSettings` | A project's name, whether it is pinned or archived, its setup script, and what its agents share. | engine | none | internal |
| `updateProject` | Renames a project, pins it, archives it, links it to a project of the organization, or changes its setup script or what its agents share. | engine | none | internal |
| `searchProjectFiles` | Finds files of a project by name, before any session runs in it. | engine | none | internal |
| `removeProject` | Takes a project off the list and archives its sessions. Its folder stays. | engine | none | internal |
| `ownSessionWorktrees` | Makes folders that an older app made the sessions' own, after an update replaced that app. It deletes nothing. | engine | none | internal |
| `getEngineSettings` | What the person set for the engine: subsessions, worktrees, hooks and conversations from other tools. | engine | none | internal |
| `updateEngineSettings` | Changes some of these settings. It keeps every setting that the call leaves out. | engine | none | internal |
| `watchEngineUpdate` | What an update of this engine waits for, then each change. | engine | none | internal |
| `listMcpServers` | The person's own MCP servers on this computer. | engine | none | internal |
| `changeMcpServer` | Adds, changes, turns on or off, or removes one MCP server. Answers the whole list. | engine | none | internal |
| `listSchedules` | The scheduled sessions of the engine's computer. | engine | none | internal |
| `watchSchedules` | The same schedules, then each change. | engine | none | internal |
| `getSchedule` | A schedule and its prompt. | engine | none | internal |
| `addSchedule` | Adds a schedule. | engine | none | internal |
| `updateSchedule` | Changes a schedule, or turns it on or off. | engine | none | internal |
| `deleteSchedule` | Deletes a schedule. The sessions it started stay. | engine | none | internal |
| `runSchedule` | Starts a run now, also of a schedule that is off, and gives the row of its session. | engine | none | internal |
| `setScheduleWebhook` | Turns a schedule's webhook on with a new token, or off. | engine | none | internal |
| `watchSharedMemory` | Whether shared memory is on, and the notes that the person's agents share on this computer, then each change. | engine | none | internal |
| `setSharedMemory` | Turns shared memory on or off. The notes stay. | engine | none | internal |
| `listNotes` | The notes of a place, or the ones that match a search, in pages. | engine | none | internal |
| `getNote` | A note and its whole text. | engine | none | internal |
| `listNoteRepositories` | The repositories that have notes or a project. | engine | none | internal |
| `readNotesForCloud` | The notes that a new cloud session may read, for `createSession`. The person's own notes never are among them. | engine | none | internal |
| `addNote` | Adds a note of the person's. | engine | none | internal |
| `changeNote` | Puts another text in a note, moves it to another place, or copies it there. | engine | none | internal |
| `deleteNotes` | Deletes notes, all of them or none. There is no undo. | engine | none | internal |
| `clearNotes` | Deletes every note of a place, or every note. There is no undo. | engine | none | internal |
| `moveNotes` | Gives the notes of a repository to the repository that a folder is in. | engine | none | internal |
| `importNotes` | Copies the notes of an agent's own memory. A note from an earlier import gets its new text. | engine | none | internal |
| `exportNotes` | Copies notes to an agent's own memory, or to a Markdown file. | engine | none | internal |
| `watchAccount` | Organizations and projects, then each change. | Gateway | `org.read` | beta |
| `watchMachines` | The person's cloud machines, then each change. | Gateway | none | internal |
| `changeMachine` | Wakes a cloud machine, puts it to sleep, or keeps it awake. | Gateway | none | internal |
| `watchAgents` | The coding agents of the server, their accounts and what is left of their plans, then each change. | both | none | internal |
| `checkAgents` | Reads the agents and their accounts again now. | both | none | internal |
| `signInAgent` | Starts the sign-in of an agent's account. The agent's `signIn` says how it goes. | both | none | internal |
| `continueAgentSignIn` | Gives a sign-in the code from its page, starts it again with a device code, or cancels it. | both | none | internal |
| `changeAgent` | Picks the account of new sessions, sets how sessions move between accounts, signs one out, or uses a reset. | both | none | internal |
| `listCustomAgents` | The approved agents of the person's own. | engine | none | internal |
| `reviewCustomAgent` | All of an agent that a session's agent proposes, for the person to decide on. | engine | none | internal |
| `approveCustomAgent` | Approves an agent of the person's own, exactly as a review showed it. | engine | none | internal |
| `declineCustomAgent` | Declines a proposed agent. | engine | none | internal |
| `revokeCustomAgent` | Takes an approval back. The agent's sessions stop, and no new one starts. | engine | none | internal |
| `startCustomAgent` | Starts a session on an approved agent. | engine | none | internal |
| `installAgent` | Installs a missing agent, or updates one, on the engine's computer. It answers when the installer starts. | engine | none | internal |
| `cancelAgentInstall` | Stops an install or an update that runs. | engine | none | internal |
| `listSessions` | A page of session rows. | both | `sessions.read` | stable |
| `listSessionDirectory` | The person's sessions on their other computers, on cloud machines and in bot runs, from Gateway's directory. | engine | none | internal |
| `watchSessions` | The same rows, then each change. | both | `sessions.read` | stable |
| `getSession` | One row, its open prompts and its current turn. | both | `sessions.read` | stable |
| `listSessionEvents` | A page of stored events after a `seq`. | both | `sessions.read` | stable |
| `watchSession` | Events after a `seq`, then live events and deltas. | both | `sessions.read` | stable |
| `getTurn` | A turn's state and result. It can wait for the turn's end. | both | `sessions.read` | stable |
| `listSessionTools` | The agent's tools, and what each needs from an app. | engine | `sessions.read` | beta |
| `listModels` | The agents and models the person can pick. | both | `models.use` | stable |
| `sendSessionMessage` | Sends a message. It starts a turn, joins the running one, or waits in the queue. | both | `sessions.steer` | stable |
| `changeQueuedMessage` | Edits, moves, holds, sends now or cancels a queued message. | both | `sessions.steer` | beta |
| `answerSessionPrompt` | Answers an open prompt. | both | `sessions.decide` | stable |
| `interruptSession` | Stops the running turn. The session stays open. | both | `sessions.steer` | stable |
| `configureSession` | Changes the agent, the model, the effort, the mode, fast mode, or who pays. | both | `sessions.steer` | beta |
| `rewindSession` | Goes back to an earlier message. | both | `sessions.steer` | beta |
| `addSessionCard` | Adds what the app itself did in the session to the log: a voice call or a purchase. | both | none | internal |
| `uploadAttachment` | Uploads a file in chunks, for a later message. | both | `sessions.steer` | beta |
| `resolveSessionStart` | The start for an intent, and the values this caller may pick. Changes nothing. | both | `sessions.start` | stable |
| `createSession` | Starts a session from an intent. | both | `sessions.start` | stable |
| `stopSession` | Ends a session. It stays readable. | both | `sessions.steer` | stable |
| `updateSession` | Renames, names, archives, pins, settles or snoozes a session, or sets if it continues at a limit's reset. | both | `sessions.steer` | stable |
| `deleteSession` | Deletes a session and its events. | both | none | internal |
| `cancelSessionStart` | Ends the start of a cloud session before its agent has the first message. Nothing of the session stays. | Gateway | none | internal |
| `startFromSession` | Starts a fork, a side chat or a subsession of a session. | both | none | internal |
| `finishSession` | Sends back, merges, keeps, discards or closes a session that comes from another one. | both | none | internal |
| `answerSessionRequest` | Answers an agent's request to start a session or to run an app action. | both | none | internal |
| `undoSessionAction` | Undoes an app action that a session's agent ran. | both | none | internal |
| `rewindSessionWithFiles` | Goes back to an earlier message and puts the files back too: both, or neither. | both | none | internal |
| `listAppActions` | The action catalog this server offers. | both | `actions.use` | beta |
| `runAppAction` | Runs one action. | both | `actions.use` | beta |
| `undoAppAction` | Undoes a reversible action. | both | `actions.use` | beta |
| `answerUiRequest` | Answers a request that the server sent to this app. | both | none | internal |
| `signInEngine` | Signs the local engine in to an account. | engine | none | internal |
| `signOutEngine` | Signs the local engine out, and forgets the sign-in that it kept. The agents that run on the account stop first. | engine | none | internal |
| `startFreshStore` | Starts a new store of saved sign-ins and keys, when the engine's own never opens again. Only on the person's yes. | engine | none | internal |
| `deleteSessionFile` | Deletes a file, if it still has the `sha256` the app read. So a person discards a new one. | both | none | internal |
| `listAgentInputs` | What the agent typed in a shared shell, as the engine recorded it. | both | none | internal |

<!-- /protocol.json -->

Workspace operations, under the `workspace` feature:

<!-- protocol.json: workspace -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `listSessionFiles` | A page of the entries in a folder. | `workspace.read` | beta |
| `searchSessionFiles` | Finds files by name, or lines by text. | `workspace.read` | beta |
| `readSessionFile` | Reads a file or a range, with its `sha256`. | `workspace.read` | beta |
| `writeSessionFile` | Writes a file, if it still has the `sha256` the app read. | none | internal |
| `getSessionChanges` | The changed files against a turn, a commit, the session's start, the base or `HEAD`. | `workspace.read` | beta |
| `getSessionDiff` | One file's changes, as hunks. | `workspace.read` | beta |
| `watchSessionChanges` | The changed files, then the list again after each change of a file or of git's state, such as a push. | `workspace.read` | beta |
| `getSessionGit` | Branch, upstream, ahead and behind, uncommitted changes, commits and pull requests. | `workspace.read` | beta |
| `runSessionGit` | Commits, fetches, pulls, pushes, creates a branch or switches branch. | none | internal |

<!-- /protocol.json -->

More workspace operations, under the `fullWorkspace` feature:

<!-- protocol.json: fullWorkspace -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `readSessionOutput` | Reads a file that an answer names, also one outside the session's folder. | none | internal |
| `listSessionDiffs` | A page of the changed files with their hunks: the whole patch in few calls. | `workspace.read` | beta |
| `openSessionPullRequest` | Commits, pushes and opens the pull request of the session's own branch, or updates the open one. | none | internal |

<!-- /protocol.json -->

Large saves, pull requests and a project's commands, under the `workspaceExtras` feature:

<!-- protocol.json: workspaceExtras -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `writeSessionUpload` | Writes a file from an upload, if it still has the `sha256` the app read: for one over `limits.fileBytes`. | none | internal |
| `getSessionPullRequests` | The pull requests that are linked to a session, and the branches its agent pushed. | none | internal |
| `changeSessionPullRequests` | Links pull requests to a session, takes them off, or says that one merged. | none | internal |
| `getProjectCommands` | The shell commands that the person keeps for a project. | none | internal |
| `setProjectCommands` | Replaces the commands of a project. It starts none. | none | internal |

<!-- /protocol.json -->

The work of a session's agent, under the `agentWork` feature:

<!-- protocol.json: agentWork -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `changeTask` | Stops a sub-agent or a command of the agent, or moves its command to the background. | none | internal |
| `readTaskOutput` | The latest output of a command that the agent runs in the background. | none | internal |
| `compactSession` | Makes the agent sum up the conversation, so its context has room. | none | internal |
| `getSessionConnection` | What the agent's process says of itself now: model, payer, account, MCP servers and skills. | none | internal |
| `stopSessionSetup` | Stops the project's setup script. The messages that wait then go to the agent. | none | internal |
| `restoreSessionFiles` | Puts the files back as they were at the end of a turn, or counts them. | none | internal |
| `changeSessionWorktree` | Moves the session to a worktree of its own, or removes its worktree. | none | internal |

<!-- /protocol.json -->

A pull request as its code host has it now, under the `pullRequests` feature:

<!-- protocol.json: pullRequests -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `getPullRequest` | A session's pull request on its code host now: checks, reviews, comments, and what a merge does. | none | internal |
| `changePullRequest` | Comments, answers, resolves or opens a review thread, or stops an automatic merge. | none | internal |
| `mergePullRequest` | Merges a pull request as the person confirmed it. Only the person's own app may call it. | none | internal |

<!-- /protocol.json -->

The pull requests of every session as they change, under the `pullRequestWatch` feature:

<!-- protocol.json: pullRequestWatch -->

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `watchPullRequests` | The pull requests of every session as the server last read them, then each change, and what is new. | engine | none | internal |
| `changePullRequestWatch` | Turns the watch of one session on or off, for the person or for its agent, or marks it as seen. | engine | none | internal |

<!-- /protocol.json -->

The start of work with git, under the `gitSetup` feature. It also adds `remotes` to `getSessionGit` and the `init`
action to `runSessionGit`:

<!-- protocol.json: gitSetup -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `getGitIdentity` | The name and email that a commit in the session's folder has. | none | internal |
| `setGitIdentity` | Saves the person's name and email for git on that computer. | none | internal |
| `draftSessionText` | A model writes the message of a commit, or the title and text of a pull request, from the changes. | none | internal |

<!-- /protocol.json -->

<!-- protocol.json: terminals -->

Terminal operations, under the `terminals` feature, are all internal:
`listTerminals`, `openTerminal`, `watchTerminal`, `writeTerminal`, `resizeTerminal`, `closeTerminal` and `changeTerminal`.

<!-- /protocol.json -->

The list of a session's terminals as it changes, under the `terminalList` feature:

<!-- protocol.json: terminalList -->

| Operation | What it does | Scope | Level |
| --- | --- | --- | --- |
| `watchTerminals` | The session's terminals, then each that opens, changes, ends or goes. | none | internal |

<!-- /protocol.json -->

- A server that does not offer an operation answers `unknown_call`.
- A server asked about a session it does not show answers `session_not_found`. That is no proof that it was deleted:
  it can belong to another organization, or to another person. An engine with no sign-in answers `engine_signed_out`,
  and so does one that does not know yet whose its sign-in is.
- Gateway answers `session_local` for a session on a person's computer that remote control does not include.
  When Gateway does not know the session at all, it answers `session_not_found`.
- The argument and answer schemas of every operation are in `protocol.json`.

## Whose sessions

Two people of one organization can use one computer login, one after the other. An engine with the `sessionsByPerson`
feature shows each of them their own sessions.

- A session belongs to the person who made it, for as long as it exists. A subsession, a fork, a side chat and a handoff
  belong to the person of the session that they came from.
- A session that names nobody shows to everyone in its organization: one that was made without an account, or before the
  engine kept whose it was.
- Another person's session is `session_not_found` in every call. It is in no list, no watch and no search. It comes back
  when its person signs in again.
- Gateway says whose a sign-in is. Until it has, `listSessions` and each `sessionsChanged` say `personUnknown: true`, and
  only the sessions that name nobody are there, with those that this sign-in made. Do not show an empty list as "no
  sessions" then. A call for any other session gets `engine_signed_out`. The engine asks again by itself.
- An app that keeps things for each session must not delete them because a session is not in a list. Delete them only
  after `session_deleted`, or when the person's own full list, without `personUnknown`, does not have the session.
- With the `schedulesByPerson` feature, a schedule belongs to the person who made it in the same way. No change to it, and
  no run, gives it to another person.
  - Another person's schedule is in no list and no watch, and every call answers as for one that does not exist.
  - It starts no run while another person is signed in. When its person is back, a run that it missed starts once, or not
    at all without `catchUp`.
  - A schedule that names nobody shows to everyone in its organization. It starts by itself only for the person who last
    saved it or turned it on.
  - `listSchedules` and each `schedulesChanged` have `personUnknown` too. A call for a schedule that is not shown then gets
    `engine_signed_out`.
- This sorts sessions and schedules for people who share a computer login. It is not a protection between them.

## Session rows

A row holds facts. Words such as "Needs you" come from the apps, not from the server.

```json
{"id": "cs_…", "kind": "code", "title": "Fix the login redirect", "state": "running", "busy": true,
 "openPrompts": 1, "queued": 0, "where": {"kind": "cloud", "machine": "cm_…"}, "org": "…", "project": "…",
 "agent": "claude", "model": null, "parent": null, "archived": false,
 "createdAt": "2026-12-21T06:30:00Z", "updatedAt": "2026-12-21T07:00:00Z",
 "actedAt": "2026-12-21T06:55:00Z", "attentionAt": "2026-12-21T06:58:00Z",
 "effort": "high", "mode": "plan", "fast": false, "name": "login-fix",
 "listing": {"pinned": true, "settled": false}}
```

- `id` is opaque. Do not parse it.
- `kind` is `code` for an agent session on an engine, or `chat` for a Nexus chat that Gateway runs.
- `state` is `starting`, `running`, `stopped` or `failed`. `stopped` and `failed` are final.
- `where.kind` is `cloud`, `local` or `server`. Read an unknown kind as "other".
- On a local session that Gateway serves, `where` also has the computer's `machine` id, its `name` and `online`.
  While `online` is false, the rest of the row is what Gateway last stored.
- `parent` is the session that started this one, when an agent delegated it.
- `updatedAt` moves with any change, an agent's work included. These do not move it: a pin, a settle, a snooze,
  a `name` and `continueAtReset`.
- `actedAt` is when a person last acted on the session: they made it, or sent it a message or a command.
  Sort by it to keep a list still while agents work.
  - It moves when the server accepts the message, also when the message waits in the queue.
  - These never change it: an agent's work, a message from another session, an answer to a prompt, a stop, a rename.
  - When it is absent, use `createdAt`.
- `attentionAt` is when a person last had a reason to look: a turn ended, in any way, or the agent asked something.
  Compare it with when the person last opened the session, to say "Finished, unread".
  - These never change it: a rename, a new model, a cost, a machine that wakes.
  - When it is absent, use `updatedAt`.
- `effort` and `mode` are the values in force. A change that the agent has not taken yet does not show.
  - The agent can change its own `mode`.
  - No `effort` beside a `mode` is the model's default. With neither, the server does not say.
  - `configureSession` takes an empty `effort` or `model` for the default.
- `fast` is fast mode: faster answers at a higher price. `configureSession` changes it.
  - A session that can have it always sends it, on or off. Whether it can depends on its agent, its model and who pays.
  - Without `fast`, do not offer it. `configureSession` then refuses `fast: true` with `invalid_request`.
- `configureSession` with a new `agent` goes on with that agent. The files and the log stay.
  - `expectedAgent` is the agent that the person saw. When the session has a third one now, nothing changes, and the
    answer is `invalid_request`.
  - `via` and `account` say who pays. Without `account`, the new agent's own sign-in pays.
- `configureSession` with `via` and no `agent` changes who pays for this one session, under the `ownKey` feature.
  An app sends it only when the person presses for it. A server never does it by itself.
  - `nexus`: the organization's own key pays for a session on the person's plan, until the plan resets. A session that
    waits for the reset goes on now. `details.planPaysFrom` is when the plan pays again.
  - `planCredits`: the credits that the person bought from the plan's maker pay past the plan's limit, until it resets.
    A session whose `limited` has `credits` waits for this press or for the reset. Its messages wait with it. `details.planCreditsUntil` is until when they pay.
  - `nexusAgent`: Nexus's own agent goes on with a session that waits for its plan, on Nexus credits. This needs the `nexusGoesOn` feature.
    `details.planAgent` is the agent that goes on again at `details.planPaysFrom`, on the plan.
  - `subscription`: the plan alone pays again now.
  - Refused with `invalid_request` and `via` in `param`: the organization has no key of its own for the agent, or the
    agent keeps its payer.
- `name` is a short name to call the session by, such as `login-fix`. The title stays what people read.
  - A name has 1 to 40 letters, digits, dots, dashes and underscores.
    It starts with a letter or a digit, and not with `t_`.
  - No other session of the organization on this server has it, in any case: `Lead` and `lead` are one name.
    An archived session keeps its name.
  - A server that keeps names sends it on every row, empty when there is none. Without `name`, do not offer it.
  - `updateSession` changes it, and an empty `name` takes it away. Nothing makes one up.
  - Text that is no name gets `invalid_request`, and a name in use gets `name_taken`.
    The message does not name a session that the caller cannot open.

- `forkOf` is the session that this one is a fork of. It may be deleted since. A side chat is no fork.
- `lastTurn` says how the latest turn ended: `{state, error}`. `state` is `done`, `failed` or `interrupted`.
  - `error` is why a failed turn failed, in words for the person. Without it, the agent did not say.
  - It is absent while a turn runs, and when none ran.

A row also says why a session at rest is not done. Each field is absent when it does not apply:

- `limited`: the person's plan refused the last turn at its usage limit.
  `scheduled` says that the session goes on by itself at `resetsAt`.
  A person's message ends it, and so do an archive and a settle.
  See "Continue after a usage limit".
- `background`: what the agent left running when its turn ended. It is absent while a turn runs.
  - `waits` says that the agent waits on some of it. `waiting` counts those things.
  - `running` counts the commands that only run, such as a dev server. A session with only those is at rest.
  - `work` lists the first 20, with what the agent waits on first. `sessions` names the sessions it waits on.
- `wake`: the agent set a wake-up for itself, at `at`, with its `reason`.
- `handoffFrom`: the session that handed its work to this one, with its title and agent at that time.

### Session details

A list on the person's own computer shows more than a row holds. `listSessions` and `watchSessions` take
`details: true`, and each row then has `details`. An app asks only a server that lists `sessionDetails`.
No other answer has them. They change often while an agent works, so ask only when the list shows them.

```json
{"status": "idle", "provider": "subscription:claude:own", "costUsd": 1.25,
 "contextTokens": 40000, "contextWindow": 200000,
 "worktree": {"branch": "ada/login", "base": "origin/main", "changes": {"files": 2, "added": 14, "removed": 3}},
 "pullRequests": ["https://github.com/acme/web/pull/9"], "pullRequest": "https://github.com/acme/web/pull/9"}
```

- `status` says what the session does now, or how its last turn ended: `idle`, `starting`, `running`, `waiting`,
  `interrupted` or `failed`. Read an unknown one as `idle`.
- `provider` is who pays, by the id that a start takes. On a plan, `costUsd` is an estimate at API prices.
- `pullRequests` holds every pull request of the session, and `pullRequest` is the one to show.
  A session that reviews a pull request has it in `review`.
- `worktree.borrowed` says that another app made the folder and its branch. They stay when the session is deleted,
  archived or cleaned up. The other app can remove the folder: `worktree.removed` is then `true` too, the session can be
  read, and a message to it is refused with the reason. The server never makes the folder again. It does not watch the
  folder: a list that is open says `removed` when the session changes, or when something is refused for this.
  See [Folders of an older app](#folders-of-an-older-app) for how the folder becomes the session's own.
- `loaded` says that the agent's process runs, also between turns.
- `source`, `startedBy`, `group` and `crossProject` say where the session comes from.
- `openRequests`, `waitsOn` and `unreadResults` count or name what waits: requests to the person, the sessions that the
  agent waits on, and results that it has not read.
- `halted`, `paused` and `spendLimit` say why a tree of sessions runs no turn by itself.
- `sideChats` holds the state of the chats beside the session. They have no row. A change of one is a change of the row.
- A field that is absent, false or 0 does not apply. No path of the computer is in them.

### Folders of an older app

An app can take the place of an older one, and bring the older app's sessions with it. While both are installed, these
sessions only borrow the folders that the older app made. When an update has replaced the older app, the new app sends
`ownSessionWorktrees` with these sessions, under the `ownWorktrees` feature. No engine does this by itself.

- The call deletes nothing and moves nothing. It takes the `borrowed` mark off, and no call puts it back. From then on
  delete, archive and clean-up treat the folder as every worktree of a session, with the same question about work that is
  on no remote.
- `otherData` is the data folder of the older app. While that app or its background service runs, the whole call is
  refused with `other_app_running`, and nothing changes. The engine keeps both from starting while it works.
- Send it only after an update that replaced the older app. The older app still has its own list of the same folders. If
  the person can start it again, a delete in one app takes the folder from the other.
- `was` is the id that the session had in the older app, when it was another one. A later delete of the session then also
  takes the saved points under that id. The engine first reads the older app's sessions: that one must have worked in the
  same folder of the same repository. If it did not, or if nobody can read them, these saved points stay.
- `left` says what stayed the older app's, and why: `folder`, or only the `savedPoints`. `owned` has every session whose
  folder is its own, also from before. So an app can send the same sessions again, with a new `idempotencyKey`.
- Only one session can own a folder. A second one still borrows it, and is in `left`. While it does, a delete of the owner
  leaves the folder and the branch, and says so. Send the second session again after that, and the folder is its own.
- Only the person's own app on that computer has this call. An agent and a remote app do not.

### Sessions inside a session

A cloud machine can hold more than one session: the one that the list shows, its subsessions and their side chats.
The list of a Gateway shows only the first. `listSessions` and `watchSessions` take `within`, a session's id:

- The answer holds that session and every one below it. Each one names its `parent`.
- It takes `details: true`, also on a server that does not list `sessionDetails`.
  A row's `sideChats` then name the chats beside it.
- Every `id` in the answer is a name for every call that takes `session`. It stays the same for the life of the session.
- `machineSession`, in `details` and in each side chat, is the id that the machine itself uses.
  An app that also talks to the machine matches the two with it. No call takes it.
- The other filters also apply. A session that is not there, or not the person's own, gets `session_not_found`.
- When the machine sleeps, the server answers what it stored last. When it stored nothing, it answers `host_offline`.
- Without `within`, a list is the same as before.

An app sends `within` only to a server that lists `nestedSessions`.

### Continue after a usage limit

- When the plan says when its limit resets, the server sets `scheduled` by itself. The person can turn it off.
- `updateSession` takes `continueAtReset`, on or off. A server that sends `limited` takes it.
  `true` gets `invalid_request` when the session has no `limited`, or its `limited` has no `resetsAt`.
- At `resetsAt`, or up to two minutes later, the server takes `limited` away.
  Then it sends "Continue where you left off." in the session, once, with every app closed too.
  That is not a person's act, so `actedAt` stays.
- "Continue now" is a message with the same words, sent with `sendSessionMessage`.
- Show these choices only while no turn runs.

### Stop and delete

- `stopSession` ends the agent. The next message starts it again.
  With `restart`, the log also says that the agent restarts, such as after its settings changed.
- `deleteSession` answers `confirmation_required` when work is only in the session's own folder.
  Ask the person. If they agree, send it again with `discardUncommitted` and a new key.
- Its answer has `left` when something stays on the disk, in words for the person.
- Two things say that a session is gone: this call's answer without an error, and a subscription that ends with
  `session_deleted`. From an engine, `session_not_found` proves nothing.

### Pin, settle and snooze

They belong to the session, not to a device or a person. `listing` holds them:

```json
{"pinned": true, "settled": false, "snoozedUntil": "2026-12-22T09:00:00Z"}
```

- `updateSession` takes `pinned`, `settled` and `snoozedUntil`. Each changes alone.
- `pinned` holds the session at the top of its project.
- `settled` is done with: out of the active list, and at rest.
  - The server lets a running turn end, then runs nothing more in the session.
  - A person's message or a new turn brings it back, and so does `settled: false`.
  - The server may settle a session itself when its pull request merges. After `settled: false` it does not.
- `snoozedUntil` keeps the session out of the active list until that time.
  - A time in the past is awake. To wake a session, send `1970-01-01T00:00:00Z`.
  - A prompt wakes it early. The server may also wake it for news, such as a change in its pull request.
- A server that keeps them sends `listing` on every row, also when all is off.
  Without `listing`, do not offer them: an older server ignores the arguments.
- An app that kept its own values for an older server moves each one once.
  - For a row with a `listing` that says nothing, call `updateSession` with the app's value. Then forget it.
  - What the session already says wins. Settle and snooze count as one value here.

## Subscriptions

### One session

```json
{"id": 9, "call": "watchSession", "args": {"session": "cs_…", "after": 120}}
{"id": 9, "ok": {"sub": 3, "head": 142}}
{"event": "sessionEvents", "sub": 3, "payload": {"session": "cs_…", "events": [{"seq": 121, "at": "…", "turn": "tu_…", "event": {"kind": "text", "id": "m_…", "text": "Done."}}]}}
{"event": "sessionLive", "sub": 3, "payload": {"session": "cs_…", "head": 142, "partials": [], "prompts": [], "turn": null, "queue": []}}
{"event": "sessionDelta", "sub": 3, "payload": {"session": "cs_…", "delta": {"id": "m_…", "text": " tests", "offset": 11}}}
```

1. `after` is the last `seq` the app has, or 0 for none.
2. The server sends the stored events after it, in pages.
3. `sessionLive` ends the catch-up. It carries the streaming text as `partials`, the open `prompts`, the current turn
   and the messages that wait, as `queue`.
4. Then the server sends each new event and each delta, in the order the engine made them.
5. A server can send `sessionLive` again on the same subscription. It does so when something in it changed and no event
   says so, such as when the machine of a session is lost with a prompt open. It replaces all that the last one said.

Rules:

- Events in one subscription come in `seq` order, with no gaps.
  Skip an event whose `seq` you already applied: the last page and the first live events can overlap.
- A server stores each event before it sends it. An event an app saw is there when it watches again.
- `after` above the server's last `seq` gets `seq_ahead`. Drop your copy of the session and watch from 0.
- There is no cap on how far back you read. A page larger than its limit holds one event only.
- An event that cannot be sent arrives with `kind` `omitted`, with its `seq`, its size and its `reason`.
  Nothing is cut without this mark.
- An event `kind` your app does not know is still a numbered event.
- A stored event never changes. A `tool` can come before its input is known, with an empty `input`.
  It then comes again as a new event, with the same `id` and its whole input, before its `toolResult`.
  Show one tool for each `id`: the later event counts.
- A `tool` event comes when the tool starts, and its `toolResult` when it ends. Between the two, the tool runs.
  In a chat, `write_page` and `edit_page` mean that the answer writes a page.
- A failed turn can give its reason twice: as the `error` of its `turnEnd`, and in an `error` event after it.
  That event then carries the `turn` that ended. Show one of them: the event also has the `detail`.
  An `error` event outside a turn has no `turn`, and says something else.
- An `error` event can have a `code`: a stable word, so an app can say it in its own words. Read an unknown one as none.
  `agent_sandbox_unavailable`: the person turned the agent sandbox on, and the agent did not start because the
  sandbox could not hold it.
- A `notice` is for the person. With `"audience": "developer"` it is about how Nexus works inside, and the person can do
  nothing about it: an app may leave it out. Read an unknown `audience` as the person.
- A server that keeps a chat as messages sends `messageId` beside `seq`, `at` and `turn`.
  A question is one message. Its whole answer is another.
  An event that no stored message has yet leaves it out, such as a tool that only started.

### Lists

`watchSessions` sends `sessionsChanged` pushes, and `watchAccount` sends `accountChanged` pushes.
`watchSchedules` sends `schedulesChanged` pushes. Each one is whole, with no `more`, and has `schedules` for `rows`.
The first pushes carry `reset: true` and the whole list in pages, with `more: true` until the last page.
Later pushes carry `rows`, to add or replace, and `removed`, a list of ids. A session in `removed` is not in this list
now. That is no proof that it was deleted.
After a reconnect, watch again and replace your list.
`watchProjects` sends `projectsChanged` pushes in the same way, with `projects` in place of `rows`. It has archived projects
too, so an app filters them itself.
`watchSharedMemory` sends `sharedMemoryChanged` pushes in the same way, with `notes` in place of `rows`.

`watchMachines` sends `machinesChanged` pushes in the same way. See [Cloud machines](#cloud-machines).

`watchAgents` sends `agentsChanged` pushes. Each one has every agent: replace what you have. See
[Agents](#agents).

### What an update waits for

An app that brings a newer engine replaces the one that runs. It does so only when nothing holds an update: an update cuts
no turn by itself. `watchEngineUpdate` says what holds it, so the app can tell the person and let them end it.

It sends `engineUpdateChanged` pushes with `waitsFor`. Each one is whole: replace what you have. An empty list means that
nothing holds an update. The engine sends it whether an update waits or not: only the app knows that it has a newer one.

```json
{"event": "engineUpdateChanged", "sub": 4, "payload": {"waitsFor": [
  {"kind": "turn", "session": "cs_…"},
  {"kind": "terminal", "session": "cs_…", "title": "npm run dev", "terminal": "sh_…"}
]}}
```

| `kind` | What it is | What ends it |
|---|---|---|
| `turn` | An agent works, or a message waits for it. | `interruptSession` |
| `question` | The person has something to answer. | The answer. With `terminal`: `changeTerminal` with `run` or `decline`. |
| `command` | A command that an agent runs apart from its turn. | With `task`: `changeTask` with `stop`. With `terminal`: `closeTerminal`. |
| `terminal` | A program in one of the person's terminals. An idle shell holds nothing. | `closeTerminal` |
| `subagent` | A subagent works. | `changeTask` with `stop` |
| `wakeUp` | An agent set a time to go on. The engine does not wait for it today. | It ends at that time. |
| `tool` | An agent waits for a tool. | What ends its turn or its subagent, which the list has too. |
| `setup` | The computer sets a project up. | It ends by itself. |
| `agentInstall` | An agent is installed or updated. `title` is its name. | `cancelAgentInstall` |

`session`, `task` and `terminal` are the ids that these operations take. Work that this app cannot see has only its `kind`,
and `since` when the engine knows it. So does work that belongs to no session, but for `agentInstall`. Offer a stop only for an entry that has the
ids for it. Read an unknown `kind` as work that ends by itself.

On Windows the engine looks for a program that the shell started. It does not see a loop that the person typed into the
shell itself, and an update ends that loop. A shell that Windows does not let the engine read holds the update until the
person closes it.

### When an app falls behind

Each server bounds what waits for each connection.
When too much waits, it may merge each item's waiting deltas into one.
If that is not enough, it ends the subscription with the most waiting data:

```json
{"event": "lagged", "sub": 3, "payload": {"session": "cs_…", "after": 150}}
```

Watch again from `after`. The stored events fill the gap.

### When a subscription ends

A server can end one subscription and keep the connection open for the others:

```json
{"event": "subscriptionEnded", "sub": 3, "payload": {"error": {"type": "permission_error", "code": "access_revoked", "message": "You no longer have access to this session."}}}
```

- `access_revoked`: the person lost access to the session.
- `session_deleted`: someone deleted the session.
- Drop the subscription's state. Do not watch it again unless the person asks.
- A code your app does not know ends the subscription in the same way.
- `terminalExit` and `lagged` also end a subscription, with their own payloads.

## Streamed text

A delta updates the text of one item, an answer or a thinking block, before the item's final event.
Servers send deltas as the engine writes them, with no reveal filter. They may merge an item's waiting deltas.

| Delta | Meaning |
| --- | --- |
| No `offset`, some `text` | The whole text so far. |
| `offset` n, some `text` | The new text, after the first n UTF-16 units of the text so far. Drop anything after them. |
| `offset` n, empty `text` | No change. The item still streams. |
| No `offset`, empty `text` | Remove the partial text. No final event follows. |

- `offset` counts UTF-16 code units: the length of a JavaScript string.
- An item's first delta, and its first after `sessionLive`, is always the whole text.
- `kind` says what the item is, as its final event does: `text` for an answer, or `thinking`.
  Without it, the server does not say.
- `parent` names the sub-agent tool call that the text belongs to. Without it, the text is the main answer.
- The final event with the same `id` replaces the partial text. Ignore later deltas for that item.
- A delta whose `offset` is past the text so far, or splits a surrogate pair, is bad.
  Drop that item's partial text. Show nothing for it until its next whole delta or its final event.
- How fast text appears is the app's choice. Nexus apps share one rule set, with public fixtures.

## Starting a session

- Send an intent. Only `text` is required, and `project` on a server without `noProject`.
  Optional: `where`, `agent`, `model`, `effort`, `mode`, `provider`, `planAccount`, `worktree`, `base`, `branch`,
  `review` and `attachments`.
- With no `project`, the session belongs to none, and its row has `project: null`. The server keeps a folder for such
  sessions, and `listProjects` leaves that folder out. It has no worktree, base, branch or review.
- `resolveSessionStart` answers `start` and `choices`, and changes nothing.
  `text` may be empty there, while the person still types.
- In `start`, each field is `{value, from}`. `from` says where the value came from:
  `asked`, `project`, `person`, `policy` or `default`.
  `start` leaves out `project`, `text` and `attachments`: they are always the caller's own.
- `choices` lists the values that this caller may pick for each field, for the start beside it.
  An empty list means: leave the field out. `branch` and `review` take any text, so they have no list.
  `moreBases` says that the repository has more branches than `base` lists. The caller may name those too.
- `base` and `branch` need a worktree. `review` is the URL of a pull request.
- `createSession` takes the same intent and the same rules.
  It answers the row, the `start` it used and the first message's `turn`.
- The engine answers `createSession` as soon as the session exists, also when the project has a setup script.
  The first message is `queued` until the script ends, and `turn` stays its id.
  If the engine restarts before that, the message waits in the session until the person sends it.
- Upload attachments first with `uploadAttachment`, with no `session`. Name them by id in `attachments`.
- The engine's `account` names who is signed in, for the start that `resolveSessionStart` shows.
  Send it in `createSession`. After a change of account, the server starts nothing: `start_refused`, with `account` in `param`.
  On Gateway each connection has one account, so it leaves the field out.
- The engine also takes `default` as `model` and `effort`: the agent's own, over what the project or the person saved.
- The engine also takes a pull request's number as `review`, for the project's own repository.
- While the row says `starting`, `cancelSessionStart` ends the start. See below.
- A caller can only narrow the person's choices. A value it may not use gets `start_refused`, with `param` naming the field.
  The server never puts another value in the place of one that was asked for.
- When a setting names a value that the caller may not use, the server takes one that it may. `from` is then `policy`.

`planAccount` names the account that pays for this one session, under the `planAccount` feature:

- It is the `id` of one of the agent's `accounts`, as `watchAgents` gives them, or an id that Gateway gives.
  The id is opaque: an app sends it as it got it. The empty id is the agent's own sign-in.
- It needs `agent`, since accounts of two agents can have the same id. The plan then pays, so leave `provider` out or
  name the agent's plan. It is not the `account` of `createSession`, which says who is signed in to Nexus.
- A server that cannot use the account answers `start_refused`, with `planAccount` in `param` and the reason in the message:
  it is unknown, signed out or of another agent, or the organization does not let plans pay.
- The session stays on the account, also near a limit, after a restart and when the start is sent again.
  When the account cannot run a turn, the turn fails. The server never takes another account or payer in its place.
  Only the person moves the session, with `configureSession`. From then on it follows `switchAccounts` like the others.
- The same `idempotencyKey` with another `planAccount` is refused.
- The answer's `start.planAccount` is the account that the session is on. Without one in the intent, a preview has the one
  that new sessions start on now. The answer of `createSession` then has `null` until the server is sure of it:
  a limit can still move the session as its agent starts. `details.account` says it later.
- It changes nothing for other sessions. `changeAgent` with `startOn` picks where new ones start.

### The first message, until the session has an event

A cloud session has no event until its agent runs. Until then, `sessionLive` and the answer to `getSession` carry its
first message, so each device of the person can show it:

```json
{"firstMessage": {"turn": "tu_…", "text": "Fix the login", "files": [{"name": "shot.png", "kind": "image"}]}}
```

- `turn` is the id that its turn has. `files` are names only, in the person's order. `kind` is `image` or `file`.
- Drop it at the session's first event. No push says that it is gone. After that, the server leaves it out.
- It stays after a start that failed, so the words are not lost.
- Whoever may read the session may read it.
- Absent: the session has an event, or the server does not say.

### Try a failed start again

A session with `state: failed` never goes on. To try again, create a new session and send the messages to it:

1. Call `createSession` with the words of `firstMessage`. Make its `idempotencyKey` from the id of the session that failed.
2. Send each message of the failed session's `queue`, in its order. Make each key from the message's old `turn`.

- So two devices that try at the same time get one session, and each message goes once.
  The device that tries with other words or settings gets `idempotency_key_reused`: the new session is there already.
- When the new session fails too, it has another id. Then the next try has new keys.
- After a failed start, a server that keeps the words still lists the waiting messages in `queue`, each one `held`.
  They are only to read. `sendNow`, an edit and a new message get `session_ended`, and the row's `queued` is 0.
  A server that does not keep them sends an empty `queue`.
- `files` are only names, so a file goes with the new session only from a device that has it.

### End a start that is still going

A cloud session can take minutes to start: it waits for a machine, clones the repository and runs the setup.
`cancelSessionStart`, under the `cancelStart` feature, ends that. Only the session's owner may, in a Nexus app.

- It works until the agent has the first message, and also on a start that failed before that.
- After `{}`, nothing of the session stays. Its machine is deleted, so it costs nothing more.
  The session leaves every list, with its first message and its files. A server that the person brought stays.
- `session_started` means that the agent has the message. Nothing changed: offer to stop or to delete the session.
- From Gateway, `session_not_found` means that the session is gone already. For the person that is the same as `{}`.
  From an engine it proves nothing: the session can belong to another organization.
- After any other error, the machine can still be there. Send the call again with the same key.
- `createSession` gives the session's id. When its answer is lost, send it again with its own key, then end the start.
- `stopSession` is for a session that has started, and keeps it. `deleteSession` deletes it in any state.

### A session from another session

`startFromSession` and `finishSession`, under the `relatedSessions` feature:

- `startFromSession` answers the new session's row. `start` says what it is:
  - `fork` goes on from the end of a turn, in a folder of its own, with the files as they were then.
    `after` is that turn's `turnEnd` event. Without it, the fork goes on from the latest turn.
    `agent` and `account` go on with another agent on the person's own plan.
  - `sideChat` is a conversation beside the session, in its folder. It reads and changes nothing.
    It starts without a message, and no session list has it.
  - `child` is a subsession with the task in `text`. Its `parent` is the session.
- `finishSession` ends such a session. `how` says what happens:
  - `sendBack`, for a fork or a side chat: its last answer goes to the session it comes from.
  - `merge`, for a subsession: its branch goes into its parent's branch. `merge.kind` says what came of it.
    After a `conflict`, nothing changed, and `merge.paths` has the files.
  - `merge`, for a session with no parent and a branch of its own, under the `mergeBack` feature:
    its branch goes into the branch it was made from, on that computer. It needs no remote, and pushes nothing.
    `base` in `getSessionGit` names that branch. The session keeps its branch, its folder and its place in the list.
    Anything in the way gets `invalid_request` with the reason, and changes nothing: work that is not committed on
    either side, an agent at work in either folder, or another branch in the project's folder.
  - `keep`, for a subsession: the same, then the other tries at the task go to the archive.
  - `discard`, for a subsession: its agent stops, and it goes to the archive.
  - `close`, for a side chat: it is deleted when nobody wrote in it. Then the answer has `deleted`.
- `discarded` has the sessions that went to the archive. `updateSession` brings one back.

### The work of a session's agent

These operations, under the `agentWork` feature, act on what runs in a session. All are internal and owner-only:

- `changeTask` takes a `change` with a `kind`. `stop` ends a sub-agent or a command, by its `task` id.
  One that ended already gets the same answer.
  `background` moves a command that runs, by its `toolCall`. `backgrounded: false` means that the agent did not move it.
- `readTaskOutput` gives the last 8 KiB that a command in the background wrote. Read again for more. No push says it.
- `compactSession` works only between turns. `instructions` says what the summary must keep.
  The answer comes when the agent takes the request. The session's events say when it is done.
- `getSessionConnection` asks the agent's process. `connection` has the fields of the `connection` event.
- `stopSessionSetup` ends the project's setup script, and the first message goes to the agent. Without a script that runs,
  it does nothing.
- On a cloud machine, the setup script starts again from the beginning when the engine stops in the middle of it. The
  first run ends before the second one begins. Write a script that a second run does not harm.
  When the first run left a git folder that is not like a clone's, the project moves whole to `~/set-aside`, and the
  setup fails and says so. Then Try again clones the project anew.
- `restoreSessionFiles` puts the files back as they were at the end of the turn `after`, and the agent forgets the later
  turns. It is refused while the agent works. With `dryRun: true` it only says what would happen.
  - A new file goes when the session's events show that the agent made it, and it is still as the agent left it.
  - Every other new file stays, also one that a command made. An older file stays as it is when git ignores it now, or
    when it is over 16 MiB now. `stayed` names 200 of them at most, and `stayedCount` says how many there are.
  - `edited` and `editedCount` say the same way which files changed after the agent's last turn and lose that change,
    for an older one comes back. The server does not know who changed them. Ask with `dryRun` first, and warn the person
    before the press. Without `editedCount`, an older server does not say it.
  - What goes or is written over is first kept in a hidden copy, next to the session's checkpoints. Without that copy,
    the call is refused and nothing changes.
  - When a file that stays is where an older one must come back, the call is refused and nothing changes.
- `changeSessionWorktree` takes `move` or `remove`, and answers the row.
  `move` takes the changes that are not committed along, and leaves the project's folder clean.
  `remove` is refused when work would be lost, and for a worktree that is `borrowed`.
- An act that the agent or the session cannot do now gets `invalid_request`, with the reason in its message.
  When no agent runs, that is the answer to `background`, `compactSession`, `readTaskOutput` and `getSessionConnection`.

### Going back with the files

`rewindSessionWithFiles`, under the `rewindFiles` feature, does what `rewindSession` does and also puts the files back.
It is internal and owner-only.

- `to` is the message, as in `rewindSession`. `after` is the last turn that ended before it, and any other turn is
  refused. `dryRun: true` changes nothing and answers what would happen to the files.
- `files` in the answer is how many files change. A file that was changed or deleted since comes back.
- A new file goes only when the session's log shows that the agent made it with its own write call, and it is as the
  agent's last turn with it left it. Every other new file stays: one that the person made or changed, and one that a
  command made. A link stays, and so does a repository inside the folder with all that is in it.
  `stayed` names the first 200 of them, and `stayedCount` says how many there are. Show them to the person.
  An older file that git ignores now, or that is over 16 MiB now, stays and is named too.
- When such a file is where an older one must come back, the call is refused and names it.
- What goes or is written over is first kept in a hidden copy, as `restoreSessionFiles` does. Without that copy, the call
  is refused and nothing changes.
- `edited` and `editedCount` say the same way which files changed after the agent's last turn and lose that change, for
  an older one comes back. The server does not know who changed them. Warn the person before the press.
- Do not call `restoreSessionFiles` and then `rewindSession`. The first one takes the later turns out of the conversation,
  and the message with them, so the second one is refused.
- Both happen, or neither. When a step fails, the server puts each file as it was and refuses with the reason.
  When it cannot do that for some files, `nexus.left` in the error lists them, with the place that holds what they had.
  The conversation is then as it was.
- When no answer comes, send the call again with the same `idempotencyKey`. The conversation goes back last, so a session
  whose message is still there can go back again.
- The `rewind` event has `files`, how many changed. Without it, the files stayed as they were.

## Turns and prompts

- `sendSessionMessage` answers `{turn, queued, position}`. `turn` is the id the message's turn has, or will have.
- `delivery` says when the message reaches the agent while a turn runs. Without it, the message waits.
  Only a server with the `messageDelivery` feature reads it. With no turn that runs, either word starts one.
  - `steer`: the message joins the turn that runs, at the agent's next step. The answer is `queued: false`.
    `getTurn` with the answer's `turn` then answers the state and the result of the turn that it joined.
  - `wait`: the message waits for the end of the turn.
  - An agent that takes no message in the middle of a turn leaves a `steer` in the queue. The answer is `queued: true`.
  - Some agents refuse a `steer` only after the answer. The message is then the next turn, before the queue.
  - Behind a turn that was stopped and has yet to end, a `steer` waits for that end, and then goes first.
  - Any other word gets `invalid_request`, with `delivery` in `param`.
- In a chat, `team` names the team that pays for the answer, by its slug. Without it, the person's default team pays.
  `webSearch` says whether the model may search the web. It stays for later messages.
  Both count from the start of the message's turn, not from its call.
  When the person cannot use the team then, the message waits, `held`, with the reason in its `error`.
  A code session answers `invalid_request` to either one, with its name in `param`.
- A server that keeps the words of waiting messages lists them in `sessionLive`: `queue` holds `{turn, text, held}`, the next one first.
  After each change it sends the whole list again, in a `sessionQueue` push: `{session, queue}`.
  Without `queue`, the server does not say which messages wait. The row's `queued` still counts them.
- When a person stops a turn or its agent, or a turn fails, each message that waits is then `held`, in its order.
  This is the same in every session. A held message stays when the agent's process ends or the server restarts.
  When another agent or a spending limit stops the turn, a server can hold them or go on.
  A person lets them all go with a new message, or with `sendNow` on one of them.
  - A new message goes first when no turn runs, or when the turn that runs was stopped and has yet to end.
    Behind any other turn it goes last. `sendNow` puts its own message first.
  - An `edit`, a `move`, a `cancel`, the answer to a prompt and another agent's message let none go.
  - When the server goes on by itself, such as after a crash or at a limit's reset, the held messages follow that turn.
- `hold` is a person's own hold on one message, such as during an edit. `held: false` ends it.
  A new message, or `sendNow` on another message, keeps it.
  So does the end of a turn or of the agent's process, a restart, and a server that goes on by itself.
  On a message that a stop or a failure held, `held: false` lets that one go on some servers, and does nothing on others.
  So an app goes on with `sendNow`, and does not `hold` a message that is `held` already.
- With `queueHeldBy`, each `held` message says who holds it, in `heldBy`. A message that is not `held` has none.
  - `person`: a person's own `hold`. It counts first, also when the server keeps the message too.
  - `engine`: the server keeps it, until a person goes on. An engine says it too for a hold from before it stored who.
  - A new holder sends a `sessionQueue`, also when `held` stays `true`.
  - An app's Resume sends the first message with `engine`, by `sendNow`. It leaves what a `person` holds.
    It also leaves a message with a word that the app does not know. The person can still send that one now.
    Without `heldBy` on a `held` message, the server does not say, and Resume takes it.
- When the server cannot start a message, such as at a limit, the message is `held` and its `error` says why.
- `changeQueuedMessage` takes a message by its `turn`: `sendNow` sends it, `cancel` takes it back.
  Whoever may read the session may read the queue. A change needs `sessions.steer`.
  `edit` replaces the text. Its `attachments` join the files that the message has.
- Every event inside a turn carries `turn`. `turnStart` and `turnEnd` events open and close it.
- `getTurn` takes `session` and `turn`. It answers `state`: `queued`, `running`, `done`, `failed` or `interrupted`.
  A finished turn also answers `result`: the agent's last answer in that turn, its usage and its cost.
- `getTurn` works on any turn the token may read. It needs no parent session.
- Long `result.text` comes in pages. The answer carries `textLength` and `nextOffset`.
  Call again with `offset` until `nextOffset` is `null`.
  `offset` counts UTF-16 units. A page never cuts a character in two.
  Any other `offset` inside a character, or past the end, gets `invalid_request`.
- `waitMs` makes `getTurn` answer when the turn ends or the wait passes. It waits `limits.turnWaitMs` at most.
- A prompt opens with an `approval` event, which carries its `requestId`. An `approvalResolved` event closes it.
- `getSession` and `sessionLive` list the open prompts: `{requestId, kind, summary, options}`.
  `options` holds only the decisions that the agent takes. `allowSession` needs a rule of the agent's for the session.
  `allowAlways` needs a rule that the agent saves for later sessions. Its option shows that `rule`.
- A prompt of kind `ui` is a tool that waits for an app with a `feature`. Only such an app can answer it.
  Its `approval` event carries the `feature` too. Any other app gets `feature_required`.
- A prompt of kind `signIn` says that the session's start waits until the person signs its `agent` in.
  It opens with a `notice` event whose `noticeKind` is `{type: "signInWait", requestId, agent}`.
  Its `summary` comes from the `agent`, not from the event's text.
  It has no options, and `answerSessionPrompt` gets `prompt_not_open`: the sign-in closes it, or a Stop.
  A machine can sleep while it waits. After the wake, the same prompt goes on.
  An app that does not know the kind can show the `summary`.
- `answerSessionPrompt` takes `session`, `requestId`, `decision`, an optional `message` and optional `answers`.
- An agent that asks questions opens a prompt of kind `question`, from the start. Its `questions` say what it asks:
  `{name, question, header, options, multiple, secret}`. Each option is `{label, description}`.
  With `secret`, hide the answer while the person types, and leave it out of `message`.
  Answer the prompt with `allow` and `answers`: each question's `name`, and a list of the labels that the person picked.
  The person's own words are one more entry in that list.
  The server gives `answers` to the agent in the form the agent reads: a question with an `id` takes the list, and one
  without takes the entries joined by a comma. `message` is what the log keeps for people.
- `answers` with any other decision than `allow` gets `invalid_request`.
  So do `answers` that leave a question out, give it no words, or name a question the prompt does not have.
  The prompt then stays open. To answer none, deny it.
- Any app may answer. The first answer wins. A later one gets `prompt_not_open`.

### An app's own cards

An app can add what it did itself in a session: a voice call that ended, or a purchase that the person approved.
`addSessionCard`, under the `sessionCards` feature, takes the event as `card`. Its `kind` is `voiceCall` or `receipt`.
The server refuses every other kind with `invalid_request`. The agent does not get the card.

### What an agent asks of the app

An agent can ask to start another session, or to run an app action that needs the person's yes.
Both are requests beside the prompts of a turn. Only a person's own app can answer one: an agent has no way to.

A server that keeps them lists them in `sessionLive` and in the answer to `getSession`:

- `requests` holds what waits for the person, the oldest first: `{id, kind}` and the part that `kind` names.
  `startSession` has `start`: the session that the agent wants, where it runs and who pays.
  `runAction` has `action`: its id, the `question` to show and one line of `detail`.
  The action `schedule.enable` also has the whole `schedule`. Show all of it: the person agrees to exactly that.
  `customAgent` has no part of its own. [Agents of the person's own](#agents-of-the-persons-own) says how it goes.
- `actions` holds what the agent changed in the app that can still be undone: `{run, action, text, at, until}`.
- After each change the server sends both lists again, in a `sessionRequests` push: `{session, requests, actions}`.
  An undo that ran out of time makes no push. The app drops it at `until`.
- Without `requests`, the server does not say. A row's `openRequests` still counts them, in a list with `details`.
- An app shows a `kind` that it does not know as a request that it cannot answer.

`answerSessionRequest`, under the `sessionRequests` feature, takes the `session`, the `request` and an `answer`:

- `new` starts the session. `place` is `computer` or `cloud`. Without it, the session starts where the request says.
  A `start` without a `place` takes none. `cloud` needs its `cloud`, and `remember` its `canRemember`.
- `here` starts none. The agent does the task in its own session.
- `dismiss` closes a request to start a session, with neither.
- `approve` runs the action. `decline` does not.
- `remember`, with `new` or `here`, saves the answer for the project's later requests.
  `later` then says where those start: `computer`, `cloud`, or `agent` for the place that each request names.
- The first answer wins. A later one gets `prompt_not_open`.

`undoSessionAction`, under the same feature, takes back an action that the session's agent ran. `run` names it.
An undo works once, until the `until` of its action: 30 minutes. The person's own undo shows no notice.
The pushes that these two cause can come before their answer.

## Remote control

With remote control on, Gateway serves a computer's sessions to their owner's other devices.
They are in the same lists and take the same operations as cloud sessions.
An app needs no other code for them than the offline state.

```json
{"where": {"kind": "local", "machine": "cp_…", "name": "Studio", "online": false}}
```

The computer:

- Remote control is off until the person accepts it on that computer. No operation of this protocol turns it on.
- It includes the sessions that start after that. An earlier session stays out until the person adds it on the computer.
- The engine opens the connection to Gateway. Nothing connects in to the computer.
- On that connection, the engine offers only the sessions that remote control includes.
  Any other session gets `session_not_found`.
- The engine stays the only writer. Gateway stores its events in `seq` order, and people can read them there.
  After a break, the engine sends the events that Gateway does not have.
- Apps on the computer use the local engine, and never wait for Gateway.

Access:

- Only the person who owns the computer sees its sessions. Anyone else gets `session_not_found`.
- A remote app never widens the permission mode that a session has.

While the computer is offline:

- `listSessions`, `watchSessions`, `getSession`, `listSessionEvents`, `watchSession` and `getTurn` work,
  with what Gateway stored.
- `sendSessionMessage` answers `queued: true`, and the message waits on Gateway.
  Its `turn` stays the same when the computer takes it. The messages go in the order the person sent them.
- `changeQueuedMessage` works on a message that waits on Gateway, so the person can take it back.
- Every other call on the session gets `computer_offline` at once. Nothing of it happens later.
  The same call with the same `idempotencyKey` works once the computer is back.
- A subscription to the session's changes or to a terminal ends with `computer_offline`.

When Gateway sends the computer a message that waited, it adds the message's `turn` to `sendSessionMessage`.
An app that sends `turn` gets `invalid_request`.

When remote control goes off, on the computer, from another device or for the organization:

- Gateway deletes its copies. The computer keeps the originals.
- The sessions leave every list, and their subscriptions end with `access_revoked`.
- Messages that wait are deleted.
- Gateway closes the engine's connection with code 4002.

## Cloud machines

Under the `machines` feature, a person's own app sees the machines that their cloud sessions run on.
Both operations are internal. The token of an agent or a machine signs nobody in here, and a third-party token gets
`client_scope`.

```json
{"id": "cm_…", "name": "calm-otter", "kind": "cloud", "state": "ready", "online": true, "session": "cs_…",
 "sleepAt": "2026-12-21T09:30:00Z", "work": [{"kind": "command", "label": "npm run dev", "ignored": "off"}],
 "hold": {"until": "2026-12-21T09:30:00Z"}}
```

- A session names its machine in `where.machine`. A machine names the session that it was made for in `session`.
- `online: false` on a machine that is `ready` means that Nexus on it does not answer now. It connects again by itself.
- `features` holds the features of the server's hello that work for the sessions on the machine.
  A machine with an older Nexus can lack some. Then offer no control for those on its sessions.
  Without the field, the server does not know, so go by the hello. It does not mean that the machine has none.
  A machine that sleeps keeps its last list.
- `start` holds the steps of a session's start, with their times. The step that runs has no `finishedAt`.
  A step that did not begin is not in it. A machine from a server that knows no steps has none.
- `failure` says why, in words for the person. `step` names the step that failed.
  `retry: false` means that the person must change something first.
- `work` says what runs on the machine. An item with `ignored` does not keep it awake.
  The server hears of it about once a minute, so it can be that old.
- A message to the session wakes its machine. An app needs no `wake` for that.

`changeMachine` takes a `change` with a `kind`, and answers the machine:

- `wake` starts a machine that sleeps. The answer can come before it is `ready`: the pushes say when it is.
- `sleep` stops what runs on it, and keeps its files.
- `hold` keeps it awake for `minutes`, or until its session is archived. It never ends an earlier hold sooner:
  for a shorter one, send `release` first.
  A machine that does not run gets `invalid_request`.
- `release` ends the hold. The machine then sleeps when it has nothing to do.
- A server that the person brought never sleeps, so each of these gets `invalid_request` for it.

## Agents

A server runs coding agents, such as Claude Code and Codex. Under the `agents` feature, a person's own app sees what
the server has of each one. Every operation here is internal. A token that an agent or a machine holds gets none of
them.

```json
{"agent": "codex", "name": "Codex", "plan": "ChatGPT", "install": {"state": "installed", "version": "0.169.0"},
 "checkedAt": "2026-12-21T09:00:00Z", "switchesAccounts": false, "can": ["signIn", "addAccount", "deviceCode"],
 "accounts": [{"id": "", "state": "signedIn", "email": "ana@example.com", "plan": "ChatGPT Plus", "starts": true,
   "limits": [{"label": "Weekly", "usedPercent": 92, "resetsAt": "2026-12-25T09:00:00Z"}]}]}
```

- Every call here takes a `machine`, as in a session's `where.machine`. Gateway needs it, since install and sign-ins
  differ from machine to machine. An engine has only its own computer. Each refuses the other form with
  `invalid_request` and `param: "machine"`.
- A watch never wakes a machine that sleeps. It sends what the server knew last, with its `checkedAt`, or no agents.
  Every other call on that machine gets `host_offline`.
- To read an agent, the server starts it and asks. This can take seconds. `checking` says that it does this now.
  Until then the values are those of the last read. Without `checkedAt` there was none.
- The server reads the agents again now and then while an app watches. `checkAgents` reads them at once.
- An account's `id` goes in the `account` of `configureSession`, and in the `planAccount` of a start.
  The empty id is the agent's own sign-in.
- Only some agents move a session that has started. They have `moveSession` in `can`.
  Any other agent keeps one account for the whole session, and `configureSession` refuses another.
  An older server never lists it, so offer no such control there.
- `limits` is empty when the plan reports none, or when `problem` says why the server could not read it.
- `signInCommand` is there when an installed agent has no `signIn` in `can`. The person runs it in a terminal.

Under the `agentAccounts` feature, the app also changes them. `can` says what works for each agent.
Without this feature and `agentInstalls`, `can` has `moveSession` at most.
The engine of a person's own computer offers it only to an app on that computer, not to one that comes through Gateway.

`signInAgent` starts the agent's own sign-in, and answers its id. The rest comes in the agent's `signIn`:

1. It is `waiting`, with a `link`. When `opened` is not set, the app opens the link in the person's browser.
2. In `deviceCode` mode, the person types `code` on that page.
   With `takesCode`, the page can show a code. The app gives it back with `continueAgentSignIn`.
3. The person signs in. The server reads the account, and the sign-in is `done`.

- A server that has no browser uses a mode that works from another computer.
- A `new` account shows in `accounts` once it is signed in. When its sign-in does not end well, nothing of it stays.
- `duplicate` means that the new account is one the agent has already. The server keeps the older one.
- One sign-in of an agent runs at a time. A second one gets `sign_in_running`.
- The sign-in goes on when the app disconnects. It ends by itself when the person does nothing.

`changeAgent` takes a `change` with a `kind`:

- `startOn` picks the account that new sessions start on. Open sessions keep theirs.
- `switchAccounts` lets sessions move to another account near a limit. `skipAccount` keeps them off one account.
  When it is off, no open session changes its account by itself.
  A session whose start named its account never moves by itself.
- `signOut` signs an account out. An account that the person added goes away. A session on it needs another account.
- `useReset` clears the account's limits now, for one of its `resets`. Ask the person first: nothing brings it back.
  Send the same `idempotencyKey` again after a lost answer, so that it uses one reset and no more.

Under the `agentInstalls` feature, the app installs and updates the agents of the person's own computer.
The app sends the agent's id and never a command. The engine runs the command that the agent's maker gives.

- `install` in `can` means that the agent is missing, and that `installAgent` can install it.
- `install.update` names a newer version. With `update` in `can`, `installAgent` updates the agent.
- An update has a `byHand` when the engine cannot run it. Show its `command` for the person to copy:
  - `otherInstaller`: another program installed the agent, such as Homebrew. The command updates it that same way.
  - `needsPassword`: the update changes files that need an administrator's password.
- The engine asks the agent's maker for the newest version, and keeps the answer for some hours.
  `checkAgents` asks again. When the maker does not answer, no update shows, or the last one that the engine knew.

`installAgent` answers its `run` at once. The rest comes in the agent's `install.run`:

1. It is `running`. `stage` is the last line that the installer said. There is no percentage.
2. It is `done`, `failed` with an `error`, or `cancelled`. `install` then has what is there now.

- One install or update runs at a time, for all agents. A second one gets `install_running`.
- `cancelAgentInstall` ends the installer. A stopped update can leave the agent missing. The app then installs it again.
- An update gets `agent_in_use` while a session works on the agent: a turn, or a command that the agent left running.
  A message that comes during the update waits for its end, and then starts the new version.
- An installer never gets an administrator's rights and never asks for a password.
  When it needs one, the run fails with `password_needed`, and the person can use the command.
- The run goes on when the app disconnects. The engine stops an installer that takes more than some 10 minutes, and the
  run fails with `install_failed`.
- An update of the engine [waits for the run](#what-an-update-waits-for). Once the engine makes way for a newer one, no
  run starts: the app asks again when the new engine is there.

## Agents of the person's own

A person can run a program of their own as an agent, when it speaks ACP. These operations are under the `customAgents`
feature. Only the engine of the person's own computer has them, and only for an app on that computer. A server, a cloud
machine and an app that comes through Gateway have none. Today the engine offers them on Linux.

An agent proposes such a program with its app tools, and only in a turn that the person started from an app that lists
`customAgents`. It cannot approve one:

1. The proposal is a request of its session, with the `kind` `customAgent`.
2. `reviewCustomAgent` takes the request's `id` and answers all of the proposal. Show every part of `proposed`, and the
   `warning`: the `program` that runs, each of its `args` apart, the `folder`, the names in `environment`, the `tools`.
3. `approveCustomAgent` takes the `review` of that answer. It approves what the answer showed, and nothing else.
   After a change, or after a later review, it gets `review_changed`. Then review and ask again.
4. `declineCustomAgent` takes the request's `id`.

- Nothing of the program runs before the approval.
- The request goes when the person decides, and when the run of the agent that proposed it ends.
- Without a `review`, the person can only decline. `problem` says why, such as a program that is not there.
- `listCustomAgents` answers the approved agents. The approvals belong to the person and the organization that are signed
  in. With nobody signed in, or while the engine cannot ask Gateway who it is, every call gets
  `custom_agents_unavailable`.
- `startCustomAgent` starts a session on an approved agent, in the folder of a `project`, and answers its id.
  Only an app that lists `customAgents` sees the session. For any other app it is not there.
- `revokeCustomAgent` takes the approval back. No new session starts from then on, and the running ones stop.
- An approval holds for the program's path and its arguments. A new file at the same path keeps it.

An app reads and steers such a session as any other. It is in the lists, and `watchSession` sends its log, its text, its
prompts and its queue. Its row has `agent` `acp`, and `customAgent` with the agent's `id` and `name`.

- It takes `getSession`, `listSessionEvents`, `getTurn`, `sendSessionMessage`, `interruptSession`, `stopSession`,
  `answerSessionPrompt`, `updateSession` and `deleteSession`. Any other call on it gets `invalid_request`.
- A message is text alone. A prompt takes `allow` or `deny` alone.
  `updateSession` takes `title`, `name`, `archived` and `pinned`.
- `interruptSession` ends the turn that runs, and the next message that waits then starts. No message is `held`.
- The messages that wait are in the agent's process alone. When the process ends, they are gone, and `getTurn` answers
  `turn_not_found` for them. `stopSession`, a revoke and a sign-out end it.
- After a revoke the session stays readable, and takes no message.
- The lists have these sessions once the engine knows who is signed in. They can come a moment after the first list.

## Workspace

For a cloud session, Gateway checks access, then forwards each call to the machine's engine.
A sleeping machine cannot answer, so Gateway answers `host_offline`. The session's events stay readable.
For a session on a person's computer, Gateway forwards in the same way and answers `computer_offline`.

- A path is relative to the session's folder. The engine resolves links first.
  A path outside the folder gets `path_outside_session`. A write under `.git` gets `path_protected`.
- Folders, searches and changed files come in pages, like the session rows: call again with `cursor` set to `next`.
- `readSessionFile` answers a range: `content`, `encoding`, the file's `size` and `sha256`, and `nextOffset`.
  Call again with `offset` until `nextOffset` is `null`. If the `sha256` differs between two ranges, start again.
  `mediaType` is what the file is by its name, such as `image/png`. Check `size` before you read all of a picture.
- `readSessionOutput` reads in the same way a file that an answer names, also outside the session's folder.
  Its `path` can be absolute, or start with `~/`.
- `listSessionFiles` with `recursive` gives every file below the folder, by path, with no sizes.
  An ignored folder such as `node_modules`, or another repository, is one entry. List it by its own path.
  In a folder with no repository, the list leaves out hidden folders and build output.
- `searchSessionFiles` by text gives one match for each line: the first. `column` is its place in the whole line,
  from 1, and `mark` is its place in `text`. Both count UTF-16 units.
- `writeSessionFile` takes `baseSha256`: the hash the app read, or `null` for a new file.
  If the file changed since, the answer is `file_changed`.
- `deleteSessionFile`, under the `deleteFile` feature, is for a new file that the person discards. To discard the change of
  another file, write what it held before. `baseSha256` is the hash of the file that the person looked at. If the file
  changed since, the answer is `file_changed`, and it stays. A folder and a link are refused with `invalid_request`: they
  stand for files that the person did not look at. The file goes for good, so ask first.
- `against` picks what changes are compared with: `turn` with a turn id, `base` or `head`.
  With `fullWorkspace` also `session`, for all that the session's turns changed, and `commit` with an `id` from
  `getSessionGit`, for that commit against its first parent.
  `getSessionGit` names the branch that `base` means in `baseBranch`, and in `recordedTurns` the turns to pick from:
  the numbers of their `turnEnd` events.
- `listSessionDiffs` gives the changed files with their hunks, in pages: a whole patch in few calls.
  A page ends when its lines reach `limits.diffBytes`. A file that is over the limit alone has `tooLarge: true` and no
  hunks.
- When the session's folder has no repository, `getSessionGit` names the ones right inside it in `repositories`.
  The changes and git operations take one of them as `repo`. Paths stay relative to the session's folder.
- `watchSessionChanges` sends `sessionChanges` pushes: the whole list in pages, `reset: true` on the first and
  `more: true` until the last. After a change, the whole list comes again.
  - It also comes again when git's state changed and maybe no file did: a commit, a push, a fetch or another branch,
    also from a shell or by the agent. So on each list, read `getSessionGit` again.
  - What moves only another session's branch sends nothing.
  - An older engine sends the list only when the list itself changed.
- `runSessionGit` takes an `action` with a `kind`: `commit`, `fetch`, `pull`, `createBranch` or `switchBranch`.
  Git's own failures answer `git_failed`.
  - With `fullWorkspace` also `push`. To commit and push, send two actions: a push that fails leaves the commit.
  - A `pull` with `rebase: true` works when both sides changed. On a conflict nothing changes, and
    `nexus.conflicts` names the files.
- `openSessionPullRequest` commits every change, pushes the session's own branch and opens its pull request.
  It answers the `url`. An open pull request gets the new commits, and keeps its title and text.
- `writeSessionUpload` writes a file over `limits.fileBytes`. Send its bytes with `uploadAttachment` and the same
  `session`, then name the `attachment` here. The checks are those of `writeSessionFile`, with no size limit but the
  upload's. A refused write keeps the upload, so the app can try again. A write that worked uses it up.
- `getSessionPullRequests` gives a session's linked pull requests, on any repository, and the branches its agent pushed.
  An app that can ask the code host looks for the pull request of each branch, and tells the server with
  `changeSessionPullRequests`: `found`, `attach`, `detach` or `merged`. The server asks no code host for these.
- `getPullRequest` asks the code host now, for a pull request that is linked to the session. It takes some seconds.
  The server signs in to the host as its computer does. On an engine that is the GitHub CLI, `gh`.
  - It answers the checks, the reviews, the comments and the review threads. In `merge` it says what a merge does now,
    or in `blocked` why there is none.
  - `code_host_failed` says why the host did not answer, in `nexus.reason`: `notInstalled`, `signedOut`, `timeout`,
    `unsupported`, `refused` or `failed`. A merge request of GitLab gets `unsupported`.
- `changePullRequest` takes a `change` with a `kind`: `comment`, `reply`, `resolve`, `reopen` or `stopAutomaticMerge`.
  The words go to the host under the name of the person.
- `mergePullRequest` merges what the person saw and confirmed: the `head`, `how` and `method` of the page.
  The server reads the pull request again first. When the head or `how` is another by now, the answer is
  `pull_request_changed`, and nothing merges. When it cannot merge, the answer is `merge_blocked`.
  - After a `timeout` the change may have gone through. Read the pull request again before you try with a new key.
- `watchPullRequests` sends `pullRequestsChanged` pushes: every session with a pull request in pages, `reset: true` on
  the first pages and `more: true` until the last. Later pushes hold the sessions that changed, and the `removed` ids.
  - The server reads each pull request again every two minutes, after a turn and after `changePullRequest` or
    `mergePullRequest`. `readAt` is the time of the last read. The checks have no `required` here: read the page for it.
  - `pullRequestNews` says what is new, once, for a notification. It comes after the push with the new state.
    With `agentTold` the agent already has it as a message. News from before you watched does not come, and news you missed after
    a drop does not come again. `pullRequestsChanged` always has the full state.
  - When `tellAgent` is turned on, the agent gets what it was not told, if that is still true: a check that is still red
    on the same run, a review, a conflict. No second `pullRequestNews` comes for it.
  - So an app does not have to send that news itself. One that does, for an older server, sends the failed checks of one
    `pullRequestNews` in one message, with an `idempotencyKey` made of these lines, joined by a line feed:
    `pullRequestNews`, the `url`, then the `url` of each `checkFailed`, or its `name` when it has no `url`, sorted. The
    server uses the same key, so the agent gets that news once, whoever is first.
  - An older app of the computer can run the watch itself. While it is connected, no push comes and
    `changePullRequestWatch` answers `watch_elsewhere`. The next read comes after it left.
- `changePullRequestWatch` takes a `change` with a `kind`: `person` and `tellAgent` with `on`, `stopAgent` or `seen`.
  It answers the session as `pullRequestsChanged` tells it.
- `remotes` of `getSessionGit` names each remote with its `host` and `repository`, never with its URL. A remote that is a
  folder has only a `name`. With no remote there is nowhere to push.
- The `init` action makes a repository of a folder that is in none. It commits nothing.
- A commit when git knows no name answers `git_failed`, with `nexus.reason` `noIdentity`. Ask the person, send
  `setGitIdentity`, then commit again. The name is for every repository on that computer that has none of its own.
- With `commitFiles`, a `commit` takes `files`: only these go in, whole, and what the person staged of other files stays
  staged. Send the paths that the person sees, so that the commit has no edits they did not look at. Both paths of a
  renamed file go in when you send one. Refused with `git_failed`, by name in `nexus.output`: a path outside the
  folder, a path with no change, and every partial commit while a merge is not finished. `draftSessionText` takes the
  same `files`, and `openSessionPullRequest` commits only them before it pushes. There an empty list commits nothing.
  A server without `commitFiles` ignores the list and commits everything, so look at the features first.
  A server offers it only when the computer of the session does as it says.
- `draftSessionText` gives words to show in a form. It commits and opens nothing. The model runs through Nexus Gateway
  with the sign-in of the server, on the account that pays for the session's organization. A server with no sign-in
  answers `engine_signed_out`. With no change to describe, the answer is `git_failed`.
- `getProjectCommands` and `setProjectCommands` name a `project` or a `session`, never both. The commands stay on the
  computer that has the project. To run one, open a terminal with its text.
- A terminal's `kind` is `shell` or `command`. A `shell` is the person's own. The agent and the person share a
  `command`, under the `sharedCommands` feature.
- `watchTerminal` takes `after`, a byte cursor, and sends `terminalOutput` pushes: `{terminal, at, data, truncated}`.
  `data` is base64. `at` is the cursor of its first byte. After a drop, watch again from your cursor.
  `truncated` is true when the server no longer keeps some bytes after your cursor.
  A cursor past the last byte gets `invalid_request`.
- `terminalExit` carries the exit code, then the subscription ends.
- An update of an app closes its engine's shells. The next engine opens each again, with its old `id`, in the same
  folder: its old text, then a new shell. Watch it again from your cursor. Nothing runs again.
- A server whose hello has no `limits.terminals` opens no shells. It can have shared commands.

Shared commands:

- The agent starts a command, or asks the person to run it. One that waits for the person is `awaitingUser`.
  `changeTerminal` with `run` starts it. Send `expected`, the text on the person's screen: with another text by now,
  it does not run.
- `driver` says whose keys it takes. `take` and `return` pass them between the person and the agent.
- `hide` keeps a terminal from the agent, and the server forgets what it printed. `run` with `private: true` hides it
  from the start.
  - `share` with `result` gives the agent that text only. The terminal stays private, with `shared: true`.
  - `share` with no `result` ends the hiding. The agent reads what comes from then on, never what came before.
- `background` moves a running command to where the agent does not wait for it, or back.
- `askAgain` asks about a declined command again. The answer is a new terminal.
- `closeTerminal` ends a command that runs or waits. One that ended leaves the list, and `restore` brings it back.
- `openTerminal` with `command` runs it once in the person's shell. With `shared: true` the agent can read it.
- With `record: true` the terminal is only a record: the agent's own tools ran the command, or the engine restarted.
  It takes only `rename`, `restore` and `closeTerminal`.
- `listTerminals` gives every open terminal, and the last 200 commands that ended. With `commandHistory`, `next` is the
  cursor of the page with older ones.
- With `commandHistory`, `agentInputs` counts how many times the agent typed in a shared shell.
  `listAgentInputs` gives the last inputs, for the person to check. What the person types is not recorded.
- `watchTerminals` sends `terminalsChanged` pushes: the first page of `listTerminals` with `reset: true`, then the
  terminals that opened, changed or ended, and the `removed` ids. Output sends none, so take `head` from
  `watchTerminal`. Older commands come only from `listTerminals`.
- With `terminalList`, a `shell` that runs has `idle`: it waits at its prompt, and no program runs in it.
  - A server that cannot tell leaves `idle` out, as on Windows. Such a shell can run something. Do not offer to close it
    as an idle one, and ask the person before you close it.
- A server without `terminalList` does not say that the list changed. List again when the session's events move, and
  after your own calls.

Access:

- A file write, a git action or a terminal can run code.
  A write can change a build script, an `.envrc`, a hooks file or `.gitmodules`, which the next command runs.
- `readSessionOutput` reads any file that the engine's own user can read. An agent can name such a file in an answer.
  Read one only when the person asks to see it.
- So `writeSessionFile`, `deleteSessionFile`, `runSessionGit`, `openSessionPullRequest`, `readSessionOutput`, every
  terminal operation and every operation under `workspaceExtras`, `agentWork`, `pullRequests`,
  `pullRequestWatch` and `gitSetup` are internal, and owner-only, in this version.
  Anyone else gets `owner_only`, before any other check.
  Nothing under `.git` is readable for anyone else either: a read gets `path_private`.
- Only the person's own app merges a pull request or writes on it. No tool of an agent offers these operations, and
  a server refuses a token that it gave to an agent.
- A person the owner shares the session with may read files, changes and git state.
- For that person, the workspace operations skip git-ignored files.
  In a folder without a git repository, they skip every file.
  Lists and searches leave them out. A read gets `path_private`. The owner sees every file.
- That person gets no `folder` and no `repositories` from `getSessionGit`. A call that names a `repo` gets
  `path_private`.
- Untracked files that git does not ignore stay readable for that person.
  They are usually the agent's new files, and they show in the session's changes.

### A project's files before a session

An app names a project's files in the first message of a new session with `searchProjectFiles`, under `projectFiles`.
It is an internal operation of the engine: only the owner's app calls it, and anyone else gets `owner_only`.

- `project` is the project's id on the engine's computer. `by` is `name`: a search by text gets `invalid_request`.
- A `path` is relative to the project's folder, as a session on that computer has it. No path is absolute.
- `tracked` says that git tracks the file. A fresh clone of its repository has only such files.
- `repositories` names the organization's project's repositories, as GitHub's `owner/name`, in the project's order.
  With it, only the files in the folder's clones of these repositories match.
  A clone is a folder right inside the project's folder whose `origin` is the repository, or the project's folder itself.
  Anything else in the folder, such as a `logs` folder, is left out.
- With `repositories`, each match also has `cloudPath`: where a cloud session finds the file.
  A cloud machine clones each repository into the project's folder, in a folder with the repository's name.
  Two repositories with the same name get `owner-name`. This holds for a project with a single repository too.
  The query matches `path` or `cloudPath`.
- For a cloud session, offer only the matches with `tracked` and use their `cloudPath`.

### Sessions elsewhere

An app lists the person's sessions on their other computers, on cloud machines and in bot runs with
`listSessionDirectory`, under `sessionDirectory`.
It is an internal operation of the engine: only the owner's app calls it.

- The engine answers Gateway's session directory as it last read it. It reads the directory every few seconds.
- The answer holds only the directory's metadata: no message and no transcript.
- It leaves out the sessions of the engine's own computer, and the sessions that ended.
- `reach` says how a message gets to the session: `direct` at once, or `held` until its computer is online.
- With no directory, `sessions` is empty and `unavailable` says why: `signedOut` or `meshOff`.

## Shared memory

Agents save notes for later sessions, and other agents read them. The notes are files on the person's computer.
With `sharedMemory`, an app shows them to the person and changes them:

- `watchSharedMemory` says whether shared memory is on, which notes there are, and each later change.
  A change by an agent or by another app comes too, usually within a second.
- `listNotes` finds notes by their words and their place, in pages. `getNote` answers the whole text of one note.
- `addNote` saves a note as the person. `changeNote` edits a note, moves it or copies it.
- `deleteNotes` deletes the notes that it names. `clearNotes` deletes every note of a place, or every note.
- `listNoteRepositories` answers the repositories that a note can be for. With `gone`, the repository is no longer on the
  computer. `moveNotes` then gives its notes to another repository.
- `importNotes` and `exportNotes` copy notes from and to the memory of Claude Code and Codex.
  `exportNotes` also writes a Markdown file.
- `setSharedMemory` turns shared memory on or off for all projects. When it is off, no agent reads or saves a note.
  The notes stay on the computer. Every operation on notes gets `shared_memory_off`.
- `sharedMemory` in `updateProject` sets what the agents of one project share.

An agent can change a note while the person reads it:

- `changeNote` and `deleteNotes` name the `version` that the person saw. If the note is another one now, the server
  changes nothing and answers `note_changed`. `nexus.current` has the note as it is now.
  For `deleteNotes`, `nexus.changed` has the notes that changed, at most 200. Show them to the person, who decides again.
- `clearNotes` names the `count` that the person agreed to. With another number of notes, it deletes nothing and answers
  `confirmation_required`, with the number in `nexus.notes`.
- No delete has an undo. Ask the person first.

Only the app's own service offers these operations, and only to a client on the same computer.
They are the person's own notes: a guest, a third-party app through Gateway and an agent's token get `unknown_call` or
no connection. An agent uses the tools of its session.

### Notes for a cloud session

A cloud session does not see the person's computer. So an app sends a copy of the notes with the start:

1. Call `readNotesForCloud` on the person's own engine, with the hosted URL of the session's `repository`.
2. Send the whole answer as `notes` in `createSession`, to a server with the `startNotes` feature.

- The engine picks the notes: the ones of that repository, then the ones that agents share in every project.
  The person's own notes never go. Neither do the notes of another repository.
- It follows `sharedMemory` of the project on that repository. With shared memory off, `notes` is empty.
- At most 100 notes go, with at most 32 KiB of text. `leftOut` counts the others.
  A server refuses more with `invalid_request` and `param` `notes`, and nothing starts.
- Read them at each start, so the session gets what is true then. Tell the person that these notes go along.
- When you send a start again with its key, the notes can be other ones by then. The session keeps the first ones.
- The session reads the notes. Version 2 has no operation that brings back what its agents write.
- Notes never stop a start. If the engine answers an error, or has no `readNotesForCloud`, start without them.
  A session on an older machine also starts without them.

## App actions

- `listAppActions` answers each action's `id`, `title`, `args` (a JSON Schema) and `tier`.
- `tier` is `read`, `reversible` or `confirm`.
- A `confirm` action first answers `confirmation_required`, with `nexus.summary` and `nexus.confirmToken`.
  If the person agrees, call again with `confirm` set to the token.
  With no `confirmToken`, the server cannot ask the person: the action runs only in Nexus itself. The engine sends none.
- A third-party token runs only `read` and `reversible` actions.
- On an engine, the actions work on the person's own sessions, projects and windows on that computer.
  Only the app's own service offers them, to a client on the same computer. A server or a cloud machine offers none.
- An action that changes something shows the person a notice in Nexus. It names the client in the hello, with an undo.
  `run` in the answer names the change for `undoAppAction`. An undo works once, for 30 minutes.
- An unknown `action` gets `action_not_found`. An action that needs an open window gets `ui_unavailable` without one.

## Requests to an app

Some tools need a screen and a person. An app offers that work in its hello `features`:
`browser`, `secret`, `window`, `consent` and `signIn`.

- `listSessionTools` answers each tool with `requires`, a list of features, and `available`.
  `available` is false while no connected app offers a required feature. A long list comes in pages.
- The engine sends a `uiRequest` push, `{id, session, feature, command, args}`, to one app that listed the feature.
- Only the owner's Nexus apps take requests. A third-party app, or a person the session is shared with, gets none.
- The app answers with `answerUiRequest`. A secret goes only to the engine. No event stores it.
- When the app cannot do the work, it answers with `error`, in plain words. The agent reads them. No event stores them.
- An app that leaves loses its requests. The next app with the feature gets them, with the same `id`.
  An app that gets an `id` twice does the work once.
- For a cloud session, Gateway sends the request to the person's Nexus apps, and returns the answer.
- With no app for the feature after the tool's wait, the caller gets `ui_unavailable`.

A `secret` or `consent` request waits for a person, so it is also an open prompt of kind `ui`:

- The request's `id` is the prompt's `requestId`. Every app sees the prompt.
- To say no, the app answers the prompt with `deny`, in `answerSessionPrompt`. That is its only option.
- After an `error`, the prompt closes with `deny` and the message `ui_failed`. After the wait, the message is
  `ui_unavailable`.

A `browser`, `window` or `signIn` request waits for no person. The app does the work by itself:

- It opens no prompt and stores no event. The session stays at work, and nothing says that it needs the person.
- The app says no with `error`. `answerSessionPrompt` gets `prompt_not_open`.
- The agent's run can end first. No push says so, and a late answer gets `prompt_not_open`.
- When no app offers the feature for 30 seconds, the agent gets `ui_unavailable` before the tool's wait is over.

A `browser` request drives the tabs of its `session`:

- `command` is the name of a browser tool, such as `browser_open`, `browser_read` or `browser_click`.
  `args` are the tool's arguments, as its schema in `tools/list` gives them.
- `answer` is the tool's result. For `browser_screenshot` it is `{data, mediaType, tab?}`, with a PNG image in base64.
  The app scales the image down until the answer fits `limits.frameBytes`.
- The app asks the person itself before an agent may control a tab, as its own rules say.
- An app on version 1 gets the browser calls first. With no app, the engine uses a hidden browser of its own.
- A cloud session uses the browser of its machine, and sends no request.

A `window` request runs an app action in the person's window:

- `command` is the name of the window command, such as `read`, `side_pane` or `propose_interface`.
  `args` are the other fields of the command.
- An app on version 1 gets the window commands first.
- The request waits for no running agent. The person's undo can send it after the agent's turn.
- With no app that offers `window`, the action gets `ui_unavailable` at once.
- To refuse a command, answer with `answer` `{error: {code, message}}`, and no other field.
  `code` is `unsupported`, `bad_input`, `policy_locked` or `ui_unavailable`. The agent gets that code.
  Any other `code` reaches the agent as `failed`.
- `error` text that starts with one of these codes also works, such as `unsupported: No themes here.`.
  The agent gets the code and the words after it. Other `error` text reaches the agent as `failed`.

The interface commands work on the theme that the window wears:

- `propose_interface` has `args` `{change, why}`. `change` is a partial theme manifest: `{light?, dark?, layout?}`.
  `why` is the agent's reason, 500 characters at most.
- The app checks `change` against the theme rules. It shows the change as a preview. The person keeps or discards it.
- `answer` is `{shown, refusals, change_id?}`. Each refusal is `{code, at, message}`.
  `change_id` is a string that the app makes for the change it shows. The choice of the person does not come back.
- With a `change_id`, the action gets an undo. Without one, it gets none.
- `read_interface` has no `args`. `answer` is `{worn, pending}`: the worn theme or `null`, and whether a proposal waits.
- `undo_interface` has `args` `{change_id}`. The app takes back that change only while the window still wears it.
  Otherwise it changes nothing.
- The engine sends a proposal without a card in the session: the preview in the app is the confirmation.
  Its change is 64 KiB at most.

A `signIn` request opens a page that a command on the engine's machine asks for, such as a CLI's sign-in:

- The engine asks the person first when an agent's command asks. The app gets the request only after that.
- The request waits for no running agent. A command that the person runs can send it.
- `open` has `args` `{id, url, site, callback}`. The app opens `url` in a new tab of `session`, and answers `{}`.
  The tab is the person's: the agent's browser tools do not list, read or drive it.
- `callback` is `{port, path}` or `null`. It is the loopback `redirect_uri` of the link, on the engine's machine.
- `callback` has `args` `{id}`. The app waits for the tab's request to `http://localhost:{port}` at `path` or under it.
  It does not load that request. It answers `{method, url, body?, contentType?}`: the request as the tab made it.
  It answers with `error` when the tab closes first.
- The engine sends that request to the port on its machine.
- `result` has `args` `{id, status, location?, error?}`: how the command's server answered.
  The app shows the outcome in the tab. When `location` is set, the tab goes there.
- With no app that offers `signIn`, the engine opens nothing. The command prints its link.

## Errors

An error is the object that Gateway's REST API returns under `error`:

```json
{"id": 12, "error": {"type": "rate_limit_error", "code": "rate_limited", "message": "Too many calls.", "nexus": {"retryAfterMs": 2000}}}
```

- `code` is stable. Branch on it, never on `message`.
- `type` is the class: `invalid_request_error`, `authentication_error`, `permission_error`, `not_found`,
  `rate_limit_error`, `billing_error` or `server_error`. Handle an unknown `code` by its `type`.
- `param` names the argument at fault. `nexus` holds details.
- Both servers and the REST API draw codes from one list.
- Retry `rate_limit_error` after `nexus.retryAfterMs`.
  Retry `server_error` and `host_offline` only for a read or a call with an `idempotencyKey`.
  Retry `engine_signed_out` once the engine has its sign-in, with the same `idempotencyKey`.
  Do not retry any other error unchanged.

| Code | Meaning |
| --- | --- |
| `protocol_unsupported` | The server does not speak this version. Its hello follows. |
| `seq_ahead` | `after` is past the session's last event. |
| `subscription_limit` | The connection has too many subscriptions. |
| `prompt_not_open` | The prompt already has an answer, or it closed. |
| `turn_not_found` | No such turn in the session. |
| `ui_unavailable` | No app can take the request. |
| `feature_required` | Only the owner's Nexus app that offers the prompt's feature may answer it. |
| `start_refused` | The caller may not use this value for a new session. `param` names the field. |
| `name_taken` | Another session has this name. |
| `engine_signed_out` | The local engine has no sign-in. |
| `store_unreadable` | The engine's store of saved sign-ins and keys does not open. Nothing changed. `startFreshStore` starts a new one. |
| `other_gateway` | The local engine was started for another Gateway. Nothing changed. |
| `access_revoked` | The person lost access to the session, or remote control went off. It ends a subscription. |
| `session_deleted` | The session was deleted. It ends a subscription. |
| `path_outside_session` | The path leaves the session's folder. |
| `path_protected` | The path is inside `.git`. |
| `path_private` | The file is git-ignored, or the folder has no git repository. Only the owner reads such files, or names a `repo`. |
| `file_changed` | The file changed after the app read it. |
| `file_not_found` | No such file or folder in the session. |
| `file_too_large` | The write is over the limit. |
| `diff_too_large` | The diff is over the limit. The answer still carries its line counts, in `nexus`. |
| `git_failed` | Git refused the action. `nexus.output` holds its message, and `nexus.conflicts` the files of a conflict. |
| `pull_request_not_found` | No such pull request is linked to the session. |
| `pull_request_changed` | The pull request changed after the app read it. Show it again before a merge. |
| `merge_blocked` | The pull request cannot merge now. The message says why. |
| `draft_failed` | The model wrote no text. The message says why, for the person. |
| `other_app_running` | The other app, or its background service, still runs. Nothing changed. Close it, then call again. |
| `watch_elsewhere` | An older app on that computer runs the watch of the pull requests. Change it there. |
| `code_host_failed` | The code host did not do this. `nexus.reason` says why. |
| `terminal_not_found` | No such terminal in the session. |
| `terminal_limit` | The session has too many open terminals. |
| `terminal_wrong_state` | The terminal's state does not allow this, such as keys after it ended. |
| `owner_only` | Only the session's owner may do this. |
| `unknown_call` | This server has no such operation. |
| `invalid_request` | The arguments do not match the schema. `param` names the field. |
| `session_not_found` | This server holds no such session. |
| `session_local` | The session lives on a person's computer, and Gateway does not serve it: remote control does not include it. |
| `session_ended` | The session stopped or failed. It takes no more commands. |
| `session_started` | The session's agent has its first message, so there is no start left to end. Nothing changed. |
| `host_offline` | Gateway cannot reach the session's machine now. |
| `computer_offline` | The session's computer is offline, and this call does not wait for it. |
| `idempotency_key_required` | This operation needs `idempotencyKey`. |
| `idempotency_key_reused` | The key came before with other arguments. |
| `confirmation_required` | The action needs the person to confirm. |
| `action_not_found` | This server offers no such app action. |
| `custom_agent_not_found` | The person has no such approved agent of their own. |
| `custom_agent_exists` | An approved agent has this name or this command already. |
| `custom_agents_unavailable` | The engine cannot run the person's own agents now. The message says why. |
| `review_changed` | This is not the last review of the proposal, or the proposal changed after it. Review it again. |
| `policy_locked` | A managed policy holds this setting. The person cannot change it either. |
| `client_scope` | The token's scopes do not allow this operation. |
| `rate_limited` | Too many calls. |

## Connections

| Close code | Meaning | What the app does |
| --- | --- | --- |
| 1000 | Normal close. | Nothing. |
| 1001 | The server is shutting down. | Reconnect. |
| 1008, before the server's hello | The hello was refused: token, origin, consent or too many connections. | Fix the cause first. |
| 1008, after it | The token no longer signs the person in. | Get a new token, then reconnect. |
| 1009 | A frame was too large. | Send smaller frames. |
| 1011 | Server error. | Reconnect. |
| 1012 | The server restarts. | Reconnect. |
| 1013 | Try again later. | Reconnect after a wait. |
| 4001 | The token expired, or it no longer signs the person in. | Get a new token, then reconnect. |
| 4002 | Remote control is off for this computer. Only an engine gets it. | Turn the switch off. Do not reconnect. |

- Reconnect with exponential backoff and full jitter.
  The first wait is a random time up to `limits.reconnectBaseMs`. Each later wait doubles, up to `limits.reconnectMaxMs`.
  Use the limits from the last hello. Reset the wait after a connection stays up for `limits.reconnectMaxMs`.
  So clients spread out after a server restart, and do not reconnect at the same time.
- After a reconnect, watch each subscription again: sessions from their last `seq`, lists from the start.
- The server sends a WebSocket ping every `limits.pingIntervalMs`.
- The server closes a connection that reads nothing, or answers no ping, for `limits.quietTimeoutMs`.
- A browser cannot see pings. An app that receives nothing for longer than the ping interval calls `ping`.
  With no answer within `limits.pingIntervalMs`, it reconnects.
- An app may ask sooner. Both clients call `ping` when a call waits and nothing came for 2 seconds.
  With nothing at all in the next 3 seconds, they reconnect. After the computer wakes they wait 1.5 seconds.
  A server answers `ping` also while other calls run. Do not go lower: one lost packet can hold a good connection for a second.
  On a slow line one large message can take longer. So after such a reconnect, wait the whole `limits.pingIntervalMs` once.

## Compatibility

- Inside version 2, every change adds: operations, optional fields, event kinds, error codes, enum values and features.
- Apps ignore unknown fields, show an unknown event kind as unreadable, and read an unknown enum value as "other".
- Servers accept apps that leave out newer optional fields.
- A missing operation on an older server answers `unknown_call`. Hide that feature.
- A change that breaks a stable operation needs version 3, under the [deprecation policy](../openapi/DEPRECATION.md).

## Schemas

- The source is Rust types in a `nexus-protocol` crate.
- A test writes `protocol.json`: a JSON Schema 2020-12 for every message, and the operation table.
  The table gives each operation's arguments, answer, scope, level, servers and features.
- TypeScript types are generated from `protocol.json`. A third party can generate a client in any language.
- CI fails when either is stale, or on a breaking change to a stable operation.

## Testing

- Conformance scenarios are public JSON scripts of frames.
  The same scripts run against the local engine, against Gateway with a fake cloud engine, and against each client.
- The independence test gates version 2. One client starts a session, then disconnects while the agent streams.
  A second client, in TypeScript with no Nexus Rust code, watches the session from 0.
  It recovers the text, answers the open prompt, and reads the turn's result. It passes against both servers.
- The agent control test gates version 2. A client starts a session that delegates two tasks.
  It reads each child's turn and the parent's result.
- A fake server plays the scenarios, so apps can test without a real server.

## Security and privacy

- Gateway serves a cloud session only to its owner and to the people the owner shares it with.
- A local session leaves its computer through this protocol only while remote control is on and includes it.
  Gateway then stores its events, and serves them to nobody but the owner.
  The events hold what the agent read and ran. Files that the agent did not read stay on the computer.
- No cookies, and no token in a URL. Gateway checks a browser's origin. The engine refuses any `Origin`.
- Each server checks the scope and the schema of every call before it acts.
- Servers never log message content. Each change of state goes to an audit log, without content or keystrokes.
- The engine keeps workspace paths inside the session's folder, even for calls that Gateway forwards.
- File writes, git actions and terminals can run code. Only a session's owner may use them in this version.
- A person a session is shared with reads its events, so they see anything the agent read or printed.
  They also read its tracked files and its untracked files that git does not ignore, and any secret in them.
  They never read git-ignored files, or any file in a folder without a git repository.
  Share a session only with people who may see its repository.

## Not in version 2

- Starting a session on a person's computer from another device.
- Isolated environments for agents, and batch jobs across machines.
  Version 2 leaves room: `where.kind` is open, rows carry `parent`, and a new feature can add operations.
- What a cloud session does with the notes it got. The machine needs to say which notes it has, and what its agents
  wrote there.
- The memory of a project that people share. It needs a store on Gateway, with an author for each note. It also needs
  rules for who can read, change and delete a note.
- Worktrees, project settings, pull request links, voice and presence.
