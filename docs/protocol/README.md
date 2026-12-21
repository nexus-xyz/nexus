# The Nexus core protocol

This page specifies the protocol between the Nexus engine and every app that shows or drives its sessions.
Read it to build a Nexus app, a third-party client, or a server that speaks the protocol.

Status: accepted as a draft, amended slice by slice.
Version 2 ships only when the checks in [Testing](#testing) pass on both servers.

- The protocol is built in small slices. A slice's pull request updates the sections of this page that it changes.
- A change to a decision on this page, such as a scope, a rule or an error's meaning, comes in a short pull request of its own.
- This page holds the wire contract and the security rules. How a server is built belongs to the slice that builds it.

## In one screen

- Every app talks to the engine the same way: JSON messages over one WebSocket per server.
- Two servers speak it. Gateway serves your account, your projects and your cloud sessions.
  The local engine (`nexus-host`) serves the sessions on its own computer.
- Local sessions never leave their computer through this protocol. Gateway never serves them.
- A call has an `id` and gets one answer. A subscription streams a session's events in order, numbered by `seq`.
- After a drop, the app watches again from the last `seq` it has. It gets every event it missed, with no gaps.
- Streamed text arrives as deltas. Deltas are not stored. The final event replaces them.
  The app decides how fast text appears, for example paragraph by paragraph.
- A session's files, changes, git state and terminals use the same connection.
- The engine decides a new session's defaults. Every app asks it, so no app copies the desktop's choices.
- The local engine runs without the desktop app. It holds its own sign-in, runs its own tools and serves any client.
- No answer cuts data without saying so. Long results come in pages.
- Errors are objects with a stable `code`, the same objects that Gateway's REST API returns.
- Rust types are the source of the schemas. TypeScript types are generated from them.
- One conformance suite tests both servers and every client library.
- Sorting, grouping, labels and state machines live in shared code outside the views.
  So the same app logic runs under GPUI, React or another toolkit.

## Words

| Word | Meaning |
| --- | --- |
| Engine | The program that runs agent sessions and stores their events: `nexus-host`, also called the core. It runs on a laptop, a server or a cloud machine. |
| Gateway | The Nexus server. It holds accounts, organizations and projects, and it stores the events of cloud sessions. |
| Session | One conversation with an agent, and its work. One engine owns it and is the only writer of its events. |
| Event | A stored record in a session, such as a message, a tool call or the end of a turn. |
| `seq` | An event's number in its session. It starts at 1 and has no gaps. |
| Delta | Text that streams before its final event. It is never stored. |
| Turn | The agent's work on one message, from start to end. Each turn has an id. |
| Prompt | A question that the agent waits on a person to answer, such as an approval. Each prompt has a stable `requestId`. |
| Operation | A named call, such as `sendSessionMessage`. Gateway's REST API uses the same names. |
| Subscription | A stream that a `watch…` operation opens and `unwatch` closes. |
| App action | An action from the shared catalog that apps and agents both run, such as "open settings". |
| Workspace | A session's folder on its engine: its files, its changes, its git state and its terminals. |
| Terminal | A shell the person opened, or a command in the session's shared terminal. Its output is a byte stream. |
| Start | Everything a new session needs: place, project, agent, model, mode, worktree and first message. |
| Tool | Something the agent calls, such as a pull request tool or the browser. Some need an app with a screen. |

## Who serves what

| Data | Gateway | Local engine |
| --- | --- | --- |
| Person and organizations | Yes | No |
| Projects | Yes | Its local projects (folders) |
| Cloud sessions: rows, events, commands, start and stop | Yes | No |
| Cloud sessions: files, changes, git and terminals | Yes, through the machine's engine | No |
| Sessions on that computer | No | Yes |
| App actions | Account actions | Machine and window actions |

| App | Gateway | Local engine |
| --- | --- | --- |
| Desktop | One connection | One connection, over the private socket, or over SSH for a server |
| Web | One connection, from the browser | Never: a web page cannot reach a local engine |
| Phone | One connection | Never |
| CLI | One connection, when it needs cloud sessions | The private socket |
| Third-party app | One connection, with an OAuth token | The private socket, on the same computer |

A cloud session runs on a cloud machine's engine. Gateway is a client of that engine.
Gateway stores the session's events, forwards its live text, checks who may read and steer it, and forwards commands.
So an app has one connection for all its cloud sessions, across machines.
It can also read a session while the session's machine sleeps.

## Transport

- WebSocket (RFC 6455). One JSON object per text frame, in UTF-8.
- Gateway: `wss://<gateway host>/v1/core`. For Nexus Cloud this is `wss://api.nexus.inc/v1/core`.
- Local engine: the WebSocket on its private socket, `~/.nexus/host/run/host.sock` by default.
  The desktop app's own engine listens in the person's runtime folder. SSH reaches a server's engine through that socket.
- The engine refuses an upgrade that carries an `Origin` header, so a web page cannot reach it.
- An app keeps one connection per server. It sends many calls on that connection at once.

Gateway also offers some of these operations over REST, under the same names ([API contract](../openapi/README.md)).
Use REST from scripts. Use the socket for anything live.

Why WebSocket, and not gRPC, gRPC-Web, Connect or WebTransport (checked in December 2026):

- One connection carries calls and many subscriptions in order. Browsers cannot open a two-way gRPC stream.
  gRPC-Web has no client or two-way streams ([streaming roadmap](https://github.com/grpc/grpc-web/blob/master/doc/streaming-roadmap.md)).
  Connect streams from a browser over one WebSocket per call ([Connect docs](https://connectrpc.com/docs/web/streaming/)).
- No browser has a full-duplex `fetch` ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/Fetch_API/Using_Fetch)).
- WebTransport is in every major browser since March 2026 ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/WebTransport_API)).
  It needs HTTP/3 up to the server, which common load balancers do not carry yet.
  The messages on this page do not depend on the transport, so WebTransport can come later as a second binding.
- Errors keep the REST API's object. Frames are text, so browser dev tools and logs show them as they are.

## Messages

There are four shapes. The first frame each way is `hello`.

```json
{"hello": {"protocol": 2, "token": "…"}}
{"id": 7, "call": "sendSessionMessage", "args": {"session": "cs_…", "text": "Run the tests"}}
{"id": 7, "ok": {"turn": "tu_…", "queued": false}}
{"id": 7, "error": {"type": "not_found", "code": "session_not_found", "message": "No session cs_…."}}
{"event": "sessionEvents", "sub": 3, "payload": {"session": "cs_…", "events": []}}
```

- The app picks `id`, a whole number unique on its connection. Answers can come back in any order.
- Order is per resource. Calls from one connection about the same resource run in the order sent.
  Calls about different resources do not wait for each other.

| Resource | Calls that share one order |
| --- | --- |
| A session's commands | `sendSessionMessage`, `changeQueuedMessage`, `answerSessionPrompt`, `interruptSession`, `configureSession`, `rewindSession`, `stopSession` and `updateSession` |
| A session's workspace changes | `writeSessionFile` and `runSessionGit` |
| One terminal | `writeTerminal`, `resizeTerminal`, `changeTerminal` and `closeTerminal` |
| One upload | The chunks of one `uploadAttachment` |

- So `sendSessionMessage` followed by `interruptSession` does what it says.
  And an interrupt never waits behind a slow `pull`.
- Reads have no order. A read sees every change that answered before the read was sent.
- `args` and `ok` are objects. Missing `args` means `{}`.
- Times are RFC 3339 strings in UTC, as in the REST API.
- A push has no `id`. A push that belongs to a subscription carries its `sub`.
- A frame over `hello.limits.frameBytes` closes the connection with code 1009.

## Hello and versions

The app sends its hello first, within 10 seconds:

```json
{"hello": {
  "protocol": 2,
  "token": "…",
  "client": {"name": "nexus-web", "version": "0.42.0"},
  "features": ["window", "secret"]
}}
```

The server answers:

```json
{"hello": {
  "protocol": 2,
  "server": {"kind": "gateway", "version": "2026.12.21", "connection": "co_8f2a…"},
  "features": ["sessions", "account", "actions"],
  "limits": {"frameBytes": 1048576, "callsPerMinute": 300, "subscriptions": 200},
  "auth": {"person": "…", "org": "…", "expiresAt": "2026-12-21T08:00:00Z"},
  "now": "2026-12-21T07:00:00Z"
}}
```

- `protocol` is the version of this message format. This page specifies version 2.
  Version 1 is the engine's older format, which today's desktop app speaks.
- A server that does not speak the app's version answers an error with code `protocol_unsupported`.
  The error carries the server's own hello, then the server closes.
  The app reconnects with the server's version if it speaks it. If not, it asks the person to update the older side.
- `features` names optional parts. A server sends a feature's messages only to an app that listed that feature.
  An app uses a server feature only when the server listed it.
  An app's features include the screen work it can do for the engine (see [Requests to an app](#requests-to-an-app)).
- `server.kind` is `gateway` or `engine`. An engine's hello also names its `machine`.
- A server lists `workspace` and `terminals` when it offers the [workspace operations](#workspace).
- `connection` names this connection in the server's logs. Show it in an app's diagnostics.
- `now` is the server's clock, for relative times.

Version 2 changes four things from version 1:

1. Errors are objects with codes, not strings.
2. Pushes belong to subscriptions, not to every connection.
3. Operations take the names on this page. Version 1's `wb_…` names stay with version 1.
4. The hello no longer signs the engine in to an account.

An engine speaks both versions until no supported desktop release needs version 1.

## Sign-in and permissions

### Gateway

- The hello carries a Gateway token. A Nexus app sends the person's token.
  A third-party client sends an OAuth access token ([guides/forks.md](../guides/forks.md)).
- A token never goes in the URL. The socket uses no cookies, so another site cannot ride a person's sign-in.
- A browser connects to Gateway's host directly.
  Gateway accepts a browser's `Origin` only when the token's client allows that origin.
  The allowed origins are Nexus's own sites and the origins that a third-party client registered.
- `auth.expiresAt` says when the token ends. Before then, call `refreshAuth` with a new token for the same person.
  At expiry, Gateway closes with code 4001. The app reconnects with a new token and watches again from its last `seq`.
- Each operation needs a scope (see [Operations](#operations)). A call outside the token's scopes gets `client_scope`.
- A connection's person never changes. Opening a connection never changes a server's identity or settings.

### Local engine

- The engine trusts the computer's own user.
  Its socket and its token file are readable only by the person's own user account.
- A Nexus app reads the token from that file and gets full access. The local engine has no scopes in this version.
- A third-party app also reads the token, and names itself in its hello.
  The engine asks the person once before it serves a new third-party app, through an app that offers `consent`.
  The answer to the hello waits for the person.
- This question guards against mistakes, not against attacks.
  A process of the same user can already read the session files on disk.
- Signing the engine in to an account is a separate internal operation. A hello never does it.
  The desktop app's sign-in and `nexus login` both call it.
- The engine keeps its own sign-in, in the system keychain or in memory only, as the person chose.
  An engine with no sign-in answers `engine_signed_out` to calls that need the account.
- A change of organization applies to new sessions. A running session keeps the organization it started in.

### The local engine's lifetime

- Any Nexus app or the CLI starts the engine when its socket does not answer.
- The engine stays up while any client is connected, or a session is busy.
- With "Keep agents running" off, it stops when the last client leaves, and its agents stop.
- With "Keep agents running" on, it stops after 15 idle minutes. A schedule that is on, or a watched pull request,
  keeps it up. It also starts when the person signs in to the computer.

## Operations

Each operation has a level.

- **Stable** follows the [deprecation policy](../openapi/DEPRECATION.md).
- **Beta** can change with 30 days' notice.
- **Internal** is for Nexus apps only. A third-party token gets `client_scope`.

A call that changes state needs `idempotencyKey` in `args`: a string the app makes, unique per person for 24 hours.
The same key with the same arguments gets the first answer again.
The same key with other arguments gets `idempotency_key_reused`.

The Scope column names the OAuth scope that a third-party token needs ([guides/forks.md](../guides/forks.md)).
A Nexus app's token carries the person's own permissions.
Three scopes are new with this protocol: `sessions.decide`, `actions.use` and `workspace.read`.
Answering a prompt is a person's decision, so it has its own scope, apart from sending messages.
Writing files and running git can run code, so they are internal in this version (see [Workspace](#workspace)).

### Connection

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `ping` | Answers `{now}`. Use it to test a quiet connection. | both | none | stable |
| `refreshAuth` | Puts a new token on a live connection. | Gateway | none | stable |
| `unwatch` | Ends a subscription. | both | none | stable |

### Account and projects

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `whoami` | The person and their current organization. | Gateway | none | stable |
| `listOrgs` | The person's organizations. | Gateway | `org.read` | stable |
| `listProjects` | The projects the person can see. The engine lists its local projects. | both | `projects.use` | stable |
| `watchAccount` | Organizations and projects, then each change to them. | Gateway | `org.read` | beta |

### Sessions

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `listSessions` | A page of session rows, filtered by project, state or archive. | both | `sessions.read` | stable |
| `watchSessions` | The same rows, then each change to them. | both | `sessions.read` | stable |
| `getSession` | One row, its open prompts and its current turn. | both | `sessions.read` | stable |
| `listSessionEvents` | A page of stored events after a `seq`. | both | `sessions.read` | stable |
| `watchSession` | Events after a `seq`, then live events and deltas. | both | `sessions.read` | stable |
| `getTurn` | A turn's state and its result, in pages when long. It can wait for the turn's end. | both | `sessions.read` | stable |
| `listSessionTools` | The agent's tools, what each needs from an app, and whether it can run now. | engine | `sessions.read` | beta |
| `listModels` | The agents and models the person can pick. | both | `models.use` | stable |

### Commands

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `sendSessionMessage` | Sends a message. It starts a turn, or it waits in the queue. | both | `sessions.steer` | stable |
| `changeQueuedMessage` | Edits, moves, holds, sends now or cancels a queued message. | both | `sessions.steer` | beta |
| `answerSessionPrompt` | Answers an open prompt, such as an approval. | both | `sessions.decide` | stable |
| `interruptSession` | Stops the running turn. The session stays open. | both | `sessions.steer` | stable |
| `configureSession` | Changes the agent, the model, the effort or the mode. | both | `sessions.steer` | beta |
| `rewindSession` | Goes back to an earlier message. | both | `sessions.steer` | beta |
| `uploadAttachment` | Uploads a file in chunks, for a later message. | both | `sessions.steer` | beta |

### Start and end

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `resolveSessionStart` | The start the engine would use for an intent, and the values this caller may pick. Changes nothing. | both | `sessions.start` | stable |
| `createSession` | Starts a session from an intent, with the same rules as `resolveSessionStart`. | both | `sessions.start` | stable |
| `stopSession` | Ends a session. A stopped session can be read but runs no more. | both | `sessions.steer` | stable |
| `updateSession` | Renames, archives or unarchives a session. | both | `sessions.steer` | stable |
| `deleteSession` | Deletes a session and its events. | both | none | internal |

### App actions

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `listAppActions` | The action catalog this server offers. | both | `actions.use` | beta |
| `runAppAction` | Runs one action. | both | `actions.use` | beta |
| `undoAppAction` | Undoes a reversible action. | both | `actions.use` | beta |
| `answerUiRequest` | Answers a request that the server sent to this app. | both | none | internal |

### Workspace

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `listSessionFiles` | A page of the entries in a folder of the session. | both | `workspace.read` | beta |
| `searchSessionFiles` | Finds files by name, or lines by text. | both | `workspace.read` | beta |
| `readSessionFile` | Reads a file, or a range of it, with its `sha256`. | both | `workspace.read` | beta |
| `writeSessionFile` | Writes a file, if it still has the `sha256` the app read. | both | none | internal |
| `getSessionChanges` | The changed files against a turn, the session's base or `HEAD`, with line counts. | both | `workspace.read` | beta |
| `getSessionDiff` | One file's changes, as hunks. | both | `workspace.read` | beta |
| `watchSessionChanges` | The changed files, then the list again on each change. | both | `workspace.read` | beta |
| `getSessionGit` | Branch, upstream, ahead and behind, uncommitted changes, recent commits and pull requests. | both | `workspace.read` | beta |
| `runSessionGit` | Commits, fetches, pulls, creates a branch or switches branch. | both | none | internal |

### Terminals

| Operation | What it does | Servers | Scope | Level |
| --- | --- | --- | --- | --- |
| `listTerminals` | The session's terminals: the person's shells and the shared commands. | both | none | internal |
| `openTerminal` | Opens a shell in the session's folder, at a size. | both | none | internal |
| `watchTerminal` | Output after a byte cursor, then live output. | both | none | internal |
| `writeTerminal` | Sends input. | both | none | internal |
| `resizeTerminal` | Changes the size. | both | none | internal |
| `closeTerminal` | Hangs up a shell and ends its processes. | both | none | internal |
| `changeTerminal` | Runs, stops, takes, returns, shares, hides, declines or renames a shared command. | both | none | internal |

A server that does not offer an operation answers `unknown_call`.
A server asked about a session it does not hold answers `session_not_found`.
Gateway answers `session_local` for a session that lives on a person's computer.
The argument and answer schemas of every operation are in `protocol.json` (see [Schemas](#schemas-and-generated-code)).

## Session rows

A row holds facts. Words such as "Needs you" or "Working" come from the view models, not from the server.

```json
{
  "id": "cs_…",
  "kind": "code",
  "title": "Fix the login redirect",
  "state": "running",
  "busy": true,
  "openPrompts": 1,
  "queued": 0,
  "where": {"kind": "cloud", "machine": "cm_…"},
  "org": "…",
  "project": "…",
  "agent": "claude",
  "model": null,
  "parent": null,
  "archived": false,
  "createdAt": "2026-12-21T06:30:00Z",
  "updatedAt": "2026-12-21T07:00:00Z"
}
```

- `id` is opaque. Gateway's cloud sessions start with `cs_` today and an engine's with `t_`. Do not parse ids.
- `kind` is `code` for an agent session on an engine, or `chat` for a Nexus chat that Gateway runs.
- `state` is `starting`, `running`, `stopped` or `failed`. `stopped` and `failed` are final.
- `busy` says a turn is running. `openPrompts` counts the prompts that wait on a person. `queued` counts waiting messages.
- `where.kind` is `cloud`, `local` or `server`. Read an unknown kind as "other": more can come.
- `parent` is the session that started this one, when an agent delegated it. Sessions form a tree.

## Subscriptions

### One session

```json
{"id": 9, "call": "watchSession", "args": {"session": "cs_…", "after": 120}}
{"id": 9, "ok": {"sub": 3, "head": 142}}
{"event": "sessionEvents", "sub": 3, "payload": {"session": "cs_…", "events": [{"seq": 121, "at": "2026-12-21T06:59:50Z", "turn": "tu_…", "event": {"kind": "text", "id": "m_…", "text": "Done."}}]}}
{"event": "sessionLive", "sub": 3, "payload": {"session": "cs_…", "head": 142, "partials": [], "prompts": [], "turn": null}}
{"event": "sessionDelta", "sub": 3, "payload": {"session": "cs_…", "delta": {"id": "m_…", "text": "Running the"}}}
{"event": "sessionDelta", "sub": 3, "payload": {"session": "cs_…", "delta": {"id": "m_…", "text": " tests", "offset": 11}}}
```

1. `after` is the last `seq` the app has, or 0 for none.
2. The server sends the stored events after it, in pages of at most 100 events or 512 KiB.
3. `sessionLive` ends the catch-up. It carries the text that streams now as `partials`, the open `prompts` and the current turn.
4. Then the server sends each new event and each delta, in the order the engine made them.

Rules:

- Events in one subscription come in `seq` order, with no gaps.
- Skip an event whose `seq` you already applied. The last page and the first live events can overlap.
- The server stores each event before it sends it. So an event an app saw is always there when it watches again.
- `after` above the server's last `seq` gets `seq_ahead`. Drop your copy of the session and watch from 0.
- A page holds at most 100 events or 512 KiB. A larger event comes alone in its own page.
- An event that does not fit a frame, or that the server did not keep, arrives with `kind` `omitted`.
  It carries its `seq`, its size and its `reason`. Nothing is cut without this mark.
- There is no cap on how far back you read. Start from 0 to get a session's whole log.
- An event `kind` your app does not know is still a numbered event. Show a short "unreadable" note and go on.

### Session rows

`watchSessions` sends `sessionsChanged` pushes.
The first ones carry `reset: true` and the whole list, in pages of 200 rows, with `more: true` until the last page.
Later pushes carry `rows`, to add or replace, and `removed`, a list of ids.
Each row changes at most once a second. After a reconnect, watch again and replace your list.

### Account

`watchAccount` sends `accountChanged` pushes for organizations and projects, in the same way.

### When an app falls behind

Each server bounds what waits for each connection, and states nothing more about how.
When too much waits, the server first merges each item's waiting deltas into one.
If that is not enough, it ends the subscription with the most waiting data:

```json
{"event": "lagged", "sub": 3, "payload": {"session": "cs_…", "after": 150}}
```

Watch again from `after`. The stored events fill the gap.
A connection that reads nothing closes after the quiet timeout (see [Connections](#connections)).

### When a subscription ends

A server can end one subscription and keep the connection open for the others:

```json
{"event": "subscriptionEnded", "sub": 3, "payload": {"error": {"type": "permission_error", "code": "access_revoked", "message": "You no longer have access to this session."}}}
```

- `access_revoked`: the session is no longer shared with the person, or they lost access to its project or organization.
- `session_deleted`: someone deleted the session.
- Drop the subscription's state. Do not watch it again unless the person asks.
- Branch on `code`. A code your app does not know ends the subscription in the same way.
- `terminalExit` and `lagged` also end a subscription. They keep their own payloads.

## Streamed text

A delta updates the text of one item, an answer or a thinking block, before the item's final event.
The engine sends at most one delta per item every 50 ms.
Servers send deltas as the engine writes them, and apply no reveal of their own.
A server may merge an item's waiting deltas into one.

| Delta | Meaning |
| --- | --- |
| No `offset`, some `text` | The whole text so far. |
| `offset` n, some `text` | The new text, after the first n UTF-16 units of the text so far. Drop anything after them. |
| `offset` n, empty `text` | No change. The item still streams. |
| No `offset`, empty `text` | Remove the partial text. No final event follows. |

- `offset` counts UTF-16 code units: the length of a JavaScript string.
- An item's first delta, and its first after `sessionLive`, is always the whole text.
- `parent` names the sub-agent's tool call that the text belongs to. Without `parent`, it is the main answer.
- The final event with the same `id` replaces the partial text. Ignore any delta for an item that already has its final event.
- A delta whose `offset` is past the text so far, or splits a surrogate pair, is bad.
  Drop that item's partial text. Show nothing for it until its next whole delta or its final event.
  To get the whole text sooner, watch again from your last `seq`. `sessionLive` carries it.

### Show replies

How fast streamed text appears is the app's choice. Nexus apps share one rule set in the session view model.
The person picks a mode in Settings › Appearance › Show replies:

| Mode | What shows |
| --- | --- |
| `paragraph` (the default) | A paragraph, a list item or a code block, once it is complete. |
| `whole` | Nothing until the reply's final event. |
| `word` | Each delta, as it arrives. |

The view model takes the time as an input. It answers the text to show and when to look again.
The rules and their fixtures are public, so a third-party app can use them or choose its own.

## Starting a session

The engine decides a new session's defaults, so every app starts sessions the same way.

- Send an intent. Only `project` and `text` are required.
- Optional fields: `where`, `agent`, `model`, `effort`, `mode`, `provider`, `worktree`, `base`, `branch`, `review` and `attachments`.
- `resolveSessionStart` answers `start` and `choices`, and changes nothing. Call it to fill a form as the person types.
- `start` holds every field. Each field says where its value came from:
  `asked`, `project`, `person`, `policy` or `default`.
- `choices` lists the values that this caller may pick for each field.
- `createSession` takes the same intent and the same rules. It answers the session row and the `start` it used.
  To start exactly what a preview showed, send the preview's fields as the intent.
- Upload attachments first with `uploadAttachment`. Name them by id in `attachments`.
- The rules respect the caller. A third-party app, a tool grant or a delegating agent can only narrow the person's choices.
  A value the caller may not use gets `start_refused`, with `param` naming the field.
- For a cloud session, Gateway applies the organization's policy and picks the machine.
  The machine's engine resolves the project's fields with the same rules.

## Turns and prompts

- `sendSessionMessage` answers `{turn, queued, position}`. `turn` is the id the message's turn has, or will have.
- Every event inside a turn carries `turn`. The `turnStart` and `turnEnd` events open and close it.
- `getTurn` with `session` and `turn` answers the turn's `state`: `queued`, `running`, `done`, `failed` or `interrupted`.
  A finished turn also answers `result`: the agent's last answer in that turn, its usage and its cost.
  So a script reads its own answer, even when someone else sent a message after it.
- `getTurn` works on any turn your token may read. It needs no parent session.
- `result.text` comes whole up to 100,000 UTF-16 units. A longer text comes in pages.
  The answer carries `textLength` and `nextOffset`. Call again with `offset` until `nextOffset` is `null`.
- `waitMs`, up to 60,000, makes `getTurn` answer when the turn ends or the wait passes. Scripts need no polling loop.
- A prompt opens with an `approval` event, which carries its `requestId`. An `approvalResolved` event closes it.
- `getSession` and `sessionLive` list the open prompts: `{requestId, kind, summary, options}`.
  `options` are the decisions the agent accepts, such as `allow`, `allowAlways` with its rule, and `deny`.
- A prompt of kind `ui` is a tool that waits for an app with a `feature` (see [Requests to an app](#requests-to-an-app)).
  Every app sees it. Only an app that offers the feature can answer it.
- `answerSessionPrompt` takes `session`, `requestId`, `decision` and an optional `message`.
  Its REST twin takes the same body.
- Any app may answer. The first answer wins. A later one gets `prompt_not_open`.

## Workspace

The workspace operations act on a session's folder on its engine.
For a cloud session, Gateway checks access, then forwards each call to the machine's engine.
A cloud machine that sleeps cannot answer, so Gateway answers `host_offline`. The session's events stay readable.

Files:

- A path is relative to the session's folder. The engine resolves links first.
  A path outside the folder gets `path_outside_session`. A write under `.git` gets `path_protected`.
- `readSessionFile` answers `content`, `encoding` (`utf8` or `base64`), `size`, `sha256` and `truncated`.
  Read a large file by `offset` and `length`.
- `writeSessionFile` takes `baseSha256`: the hash the app read, or `null` for a new file.
  If the file changed since, the answer is `file_changed`. Read it again, then decide.

Changes and git:

- `getSessionChanges` takes `against`: `turn` with a turn id, `base`, or `head`.
- `watchSessionChanges` sends `sessionChanges` pushes, at most one per second.
- `runSessionGit` takes an `action` with a `kind`: `commit`, `fetch`, `pull`, `createBranch` or `switchBranch`.
  Git's own failures answer `git_failed`, with git's message in `nexus.output`.

Terminals:

- A terminal's `kind` is `shell` or `command`.
- `watchTerminal` takes `after`, a byte cursor. It sends `terminalOutput` pushes: `{terminal, at, data, truncated}`.
  `data` is base64. `at` is the cursor of its first byte. `truncated` says older bytes were dropped.
- `terminalExit` carries the exit code, then the subscription ends.
- After a drop, watch again from your cursor. You lose nothing that the engine still keeps.
- Calls about one terminal run in order, so keys from `writeTerminal` stay in order.
- A shell nobody used for 10 minutes closes, if nothing runs in it.

Access:

- A file write or a git action can run code.
  A write can change a build script, an `.envrc`, a file that `core.hooksPath` names, or `.gitmodules`.
  The next commit, pull or agent command then runs it.
- So `writeSessionFile`, `runSessionGit` and the terminal operations are internal in this version.
  Only the session's owner may call them. A terminal runs any command, outside the agent's approval mode.
- A person the owner shares the session with may read files, changes and git state.
- For that person, the workspace operations skip git-ignored files, such as `.env` files and local keys.
  Lists and searches leave them out. A read gets `path_private`. The owner sees every file.
- The audit log records each change: operation, path and sizes. It never records content or keystrokes.

## App actions

The app action catalog is one list that apps, keyboard shortcuts and agents share
([`app_actions`](../../crates/nexus-workbench/src/app_actions/mod.rs)).

- `listAppActions` answers each action's `id`, `title`, `args` (a JSON Schema), `tier` and display hints.
- `tier` is `read`, `reversible` or `confirm`.
- `runAppAction` takes `action`, `args` and `idempotencyKey`.
- A `confirm` action first answers the error `confirmation_required`, with `nexus.summary` and `nexus.confirmToken`.
  Show the summary to the person. If they agree, call again with `confirm` set to the token.
- A third-party token runs only `read` and `reversible` actions.

## Requests to an app

Some work needs a screen and a person. An app offers that work in its hello `features`:

| Feature | What the app does |
| --- | --- |
| `browser` | Opens a page in a browser that it shows. |
| `secret` | Asks the person for a secret, such as an API key. |
| `window` | Acts on its own window, for example opens settings. |
| `consent` | Asks the person to allow something, such as a new local app. |

The engine runs most tools itself, with no app: pull request tools, memory, schedules and MCP servers from settings.
Only tools that need a person or a screen ask an app.

- `listSessionTools` answers each tool with `requires`, a list of features, and `available`.
  `available` is false while no connected app offers a required feature.
- The engine sends a `uiRequest` push: `{id, feature, command, args}`.
  It goes to one app that listed the feature: the one that connected most recently.
- The app answers with `answerUiRequest`. A secret goes only to the engine. No event stores it.
- While the request waits, it is an open prompt of kind `ui`, with its `feature`. Every app sees it.
- An app with the feature that connects while the request waits gets it.
- The browser runs in the engine by default, on a headless browser. An app with `browser` can show it.
- For a cloud session, Gateway sends the request to the person's Nexus apps on Gateway, and returns the answer.
- With no app for the feature after the tool's wait, the caller gets `ui_unavailable`.

## Errors

An error is the object that Gateway's REST API returns under `error`:

```json
{"id": 12, "error": {"type": "rate_limit_error", "code": "rate_limited", "message": "Too many calls.", "nexus": {"retryAfterMs": 2000}}}
```

- `code` is stable. Branch on it, never on `message`.
- `type` is the class: `invalid_request_error`, `authentication_error`, `permission_error`, `not_found`,
  `rate_limit_error`, `billing_error` or `server_error`. Handle an unknown `code` by its `type`.
- `param` names the argument at fault, when there is one.
- `nexus` holds details, when an error has any.
- Both servers and the REST API draw codes from one list.

The codes this protocol adds:

| Code | Meaning |
| --- | --- |
| `protocol_unsupported` | The server does not speak this version. Its hello follows. |
| `seq_ahead` | `after` is past the session's last event. |
| `subscription_limit` | The connection has too many subscriptions. |
| `prompt_not_open` | The prompt already has an answer, or it closed. |
| `turn_not_found` | No such turn in the session. |
| `ui_unavailable` | No app can take the request, and the engine has no fallback. |
| `start_refused` | The caller may not use this value for a new session. `param` names the field. |
| `engine_signed_out` | The local engine has no sign-in. A Nexus app must sign it in. |
| `access_revoked` | The person lost access to the session. It ends a subscription. |
| `session_deleted` | The session was deleted. It ends a subscription. |
| `path_outside_session` | The path leaves the session's folder. |
| `path_protected` | The path is inside `.git`, which the workspace operations do not write. |
| `path_private` | The file is git-ignored, and only the session's owner reads such files. |
| `file_changed` | The file changed after the app read it. |
| `file_too_large` | The write is over the limit. |
| `diff_too_large` | The diff is over the limit. The answer still carries its line counts. |
| `git_failed` | Git refused the action. `nexus.output` holds its message. |
| `terminal_not_found` | No such terminal in the session. |

Codes from the REST API that apps meet often:

| Code | Meaning |
| --- | --- |
| `unknown_call` | This server has no such operation. |
| `invalid_request` | The arguments do not match the schema. `param` names the field. |
| `session_not_found` | This server holds no such session. |
| `session_local` | The session lives on a person's computer. Gateway does not serve it. |
| `session_ended` | The session stopped or failed. It takes no more commands. |
| `host_offline` | Gateway cannot reach the session's machine now. |
| `idempotency_key_required` | This operation needs `idempotencyKey`. |
| `idempotency_key_reused` | The key came before with other arguments. |
| `confirmation_required` | The action needs the person to confirm. |
| `client_scope` | The token's scopes do not allow this operation. |
| `rate_limited` | Too many calls. `nexus.retryAfterMs` says when to retry. |

Retry rules:

- `rate_limit_error`: wait `nexus.retryAfterMs`, then retry.
- `server_error` and `host_offline`: retry a call with an `idempotencyKey`, or a read, with backoff.
- Any other error: do not retry the same call unchanged.

## Connections

| Close code | Meaning | What the app does |
| --- | --- | --- |
| 1000 | Normal close. | Nothing. |
| 1001 | The server is shutting down. | Reconnect. |
| 1008 | The hello was refused: token, origin, consent or too many connections. | Fix the cause first. |
| 1009 | A frame was too large. | Send smaller frames. |
| 1011 | Server error. | Reconnect. |
| 1012 | The server restarts. | Reconnect. |
| 1013 | Try again later. | Reconnect after the wait. |
| 4001 | The token expired. | Get a new token, then reconnect. |

- Reconnect with exponential backoff and random jitter, up to 30 seconds between tries.
  Reset the wait once a connection stays up.
- After a reconnect, watch each subscription again: sessions from their last `seq`, lists from the start.
- The server sends a WebSocket ping every 20 seconds.
- The quiet timeout is 45 seconds. The server closes a connection that reads nothing, or answers no ping, for that long.
- A browser cannot see pings. So an app that has received nothing for longer than the ping interval calls `ping`.
  With no answer, it reconnects.

## Limits

Each server states its own values in its hello. These are the defaults.

| Limit | Default |
| --- | --- |
| Frame | 1 MiB |
| Connections per person, per server | 16 |
| Calls per minute, per connection | 300. Third-party clients also have their tier's limits ([guides/forks.md](../guides/forks.md)). |
| Subscriptions per connection | 200 |
| Events per page | 100, or 512 KiB. A larger event comes alone. |
| Turn text per `getTurn` page | 100,000 UTF-16 units |
| `getTurn` `waitMs` | 60,000 |
| Session rows per page | 200 |
| Time to send the hello | 10 seconds |
| Quiet timeout | 45 seconds |
| File content per `readSessionFile` or `writeSessionFile` | 512 KiB |
| A diff per `getSessionDiff` | 512 KiB |
| Folder entries per page / search matches per page | 1,000 / 200 |
| Terminals per session | 16 |
| Output per `terminalOutput` push | 64 KiB |
| `writeTerminal` | 64 KiB per call, and 50 calls a second per terminal. These calls do not count in `callsPerMinute`. |

## Compatibility

- Inside version 2, every change adds. A change can add operations, optional fields, event kinds, error codes,
  enum values and features.
- Apps ignore unknown fields. They show an unknown event kind as unreadable.
  They read an unknown enum value as "other", and handle an unknown error code by its `type`.
- Servers accept apps that leave out newer optional fields.
- An app may meet an older server. A missing operation answers `unknown_call`. Hide that feature.
- A change that breaks a stable operation needs version 3.
  The old version then keeps working as the [deprecation policy](../openapi/DEPRECATION.md) says.
- CI compares `protocol.json` with main's copy. It fails on a breaking change to a stable operation.

## Schemas and generated code

- The source is Rust types in a `nexus-protocol` crate, with the session event types beside it.
  Today the event types are in [`event.rs`](../../crates/nexus-workbench/src/event.rs).
- A test writes `protocol.json`: a JSON Schema 2020-12 for every message, and the operation table.
  The table gives each operation's arguments, answer, scope, level, servers and features.
  CI fails when the file is stale.
- TypeScript types are generated from `protocol.json` into `@nexus/kit`. CI fails when they are stale.
  The hand-written copy, [`contract.ts`](../../crates/nexus-workbench/contract.ts), then goes away.
- This page's operation tables will be generated from the same file.
- A third party can generate a client in any language from `protocol.json`.

## Building an app on it

An app has four layers. Only the last one depends on the UI toolkit.

| Layer | What it does |
| --- | --- |
| Client | Connects, signs in, calls, subscribes, resumes after a drop and backs off. |
| Store | Folds pushes into one state: rows, events, partial text, open prompts and turns. |
| View models | Pure functions from state and time to what a screen shows: groups, order, labels, relative times, how streamed text appears, the composer's states. |
| Views | Draw, and send what the person does, in GPUI, React or any toolkit. |

Nexus writes the client, the store and the view models once, in Rust. TypeScript apps get them as WebAssembly.
Rules for every app:

- Views never sort, group, label or decide state. They call a view model.
  A rule inside a view must be written again for every toolkit.
- Views never open a socket or call `fetch`. They call the client or the store.
- Use the generated types. Do not keep an app's own copy of a wire type.
- The store owns session state. A view keeps only its own state: scroll, hover, focus and drafts.
- Every view model ships JSON fixtures. A copy in another language must pass them.

These rules extend the repository's rule on plain functions ([engineering/rules.md](../engineering/rules.md)).

Per platform:

- GPUI, on the desktop and on the web, uses the Rust layers directly.
- In Electron, the main process holds both connections and the tokens. No token reaches the renderer.
  The bridge forwards protocol messages unchanged, and adds no API of its own.
- The phone app's JavaScript engine has no WebAssembly.
  So the phone keeps a TypeScript copy of the store and the view models. That copy passes the shared fixtures.

### A third-party app

1. Read this page and `protocol.json`. The TypeScript client and its types go to npm when version 2 ships.
2. Get an OAuth client ID ([guides/forks.md](../guides/forks.md)).
3. Run the conformance scenarios against the fake server, then against Gateway.

In version 2, a third-party token gets `client_scope` for cloud sessions on Gateway, as on the REST API today.
It can use the account operations, and a local engine on the same computer.
Cloud sessions open to registered clients after the independence test, the load test and an abuse review pass.

## Testing

- **Conformance scenarios** are public JSON scripts of frames, beside the protocol crate.
  The same scripts run against the local engine, against Gateway with a fake cloud engine, and against each client.
- **The independence test** gates version 2. One client starts a session, then disconnects while the agent streams.
  A second client, in TypeScript with no Nexus Rust code, watches the session from 0.
  It recovers the partial and the finished text, answers the open prompt, and reads the turn's result with `getTurn`.
  It must pass against both servers.
- **The agent control test** also gates version 2. A client starts a session that delegates two tasks.
  It reads each child's turn and the parent's result. A failed child shows in the parent's result, state and cost.
- **The desktop-closed test** runs a CLI session with no desktop app.
  The agent uses pull request tools, memory, an MCP server and the browser, and a schedule fires.
- **The fake server** plays scenarios with a fake clock. Apps use it for tests and screenshots.
- **View-model fixtures** give a state and pushes, and the view data each must produce.
- **Schema checks** keep `protocol.json` and the TypeScript types current, and block breaking changes.
- **Fuzzing** covers each server's frame reader.
- **Workspace security tests** try paths outside the folder, links, sizes, scopes, git-ignored files and owner-only operations.
- **Load tests** check that Gateway meets the targets below, with no `lagged` for a client that keeps up.

## Security and privacy

- Gateway serves a cloud session only to its owner and to the people the owner shares it with.
- Local sessions never leave their computer through this protocol.
- The protocol uses no cookies and puts no token in a URL. Gateway checks a browser's origin.
- Each server checks the scope of every call. A third-party token cannot delete sessions or run `confirm` actions.
- Each server checks a call's arguments against the schema before it acts.
- Servers log operation names, sizes, codes and timings. They never log message content.
- Each change of state goes to an audit log: who, which operation, which session and when.
- Workspace paths stay inside the session's folder. The engine checks this, even for calls that Gateway forwards.
- A file write or a git action can run code, as a terminal can. Only a session's owner may use them in this version.
- A person a session is shared with reads its events, so they see anything the agent read or printed.
  They also read its tracked files, and any secret committed in them. They never read git-ignored files.
  Share a session only with people who may see its repository.

## Performance

| Path | Target |
| --- | --- |
| Local engine: a delta from the engine to the app | p95 ≤ 20 ms |
| Cloud: a delta from the machine's engine to the app, in one region | p50 ≤ 150 ms, p95 ≤ 400 ms |
| Gateway: from the hello to the first page of session rows | p95 ≤ 300 ms |
| Resume a session of 2,000 events over 10 Mbit/s | ≤ 2 s |
| Cloud terminal: a key to its echo, in one region | p50 ≤ 80 ms, p95 ≤ 200 ms |

- JSON is fast enough at these sizes. A binary encoding can come later, as a feature.

## Not in version 2

- Reaching a local engine from another device.
- Isolated environments for agents, and batch jobs across many machines. Version 2 leaves room for them:
  `where.kind` is open, rows carry `parent`, and a new feature can add their operations.
- Worktrees, project settings, pull request links, schedules, voice and presence.
- One subscription as server-sent events over REST.

## Why this shape

- **WebSocket and JSON.** Every app platform has both, including browsers. One connection carries calls and streams in order.
- **Not gRPC, gRPC-Web, Connect or WebTransport, for now.** See [Transport](#transport).
- **Not GraphQL.** Its strength is queries. A session is an ordered stream that resumes by number.
- **Not MCP.** MCP lets an agent call tools. It has no event numbers, no resume and no per-session streams.
  Nexus still offers MCP to agents, over the same operations.
- **Not JSON-RPC 2.0.** Its error codes are numbers. This protocol shares string codes with Gateway's REST API.
- **Not the agent side.** Nexus talks to agents through agent drivers and ACP. This page is the side between apps and Nexus.
- **Text reveal in the app, not the server.** Each person picks a mode, and every app shows text the same way.
- **Gateway in the middle for cloud sessions.** One connection serves all of a person's cloud sessions.
  A session stays readable while its machine sleeps.
  Sign-in, scopes, limits and logs live in one place.
