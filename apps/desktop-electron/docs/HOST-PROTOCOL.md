# Host protocol for the Electron client

This doc is for the people who build the Electron desktop client.
It describes the wire protocol between a client and the Rust workbench host (`nexus-host`).
The Electron app uses it to run Code sessions in place of the GPUI window.

All facts come from the Rust source in this repository.
Each fact has a `file:line` reference.
Text marked "Not confirmed" is an inference that the source does not state directly.

## Contents

1. [Summary](#1-summary)
2. [The local background service](#2-the-local-background-service)
3. [The WebSocket connection](#3-the-websocket-connection)
4. [Hello](#4-hello)
5. [Requests, replies and pushes](#5-requests-replies-and-pushes)
6. [Push events](#6-push-events)
7. [Catch-up after a reconnect](#7-catch-up-after-a-reconnect)
8. [Commands for the core flows](#8-commands-for-the-core-flows)
9. [Shared types](#9-shared-types)
10. [Session events (`WbEvent`)](#10-session-events-wbevent)
11. [Host calls](#11-host-calls)
12. [Sign-in to Gateway](#12-sign-in-to-gateway)
13. [User, organizations and switching](#13-user-organizations-and-switching)
14. [Cloud sessions through the Gateway relay](#14-cloud-sessions-through-the-gateway-relay)
15. [Minimal app checklist](#15-minimal-app-checklist)
16. [Open questions](#16-open-questions)

## 1. Summary

The client talks to the host over one WebSocket.
Every frame is a JSON text frame.
The client sends a hello first, then requests.
The host sends replies and push events on the same socket.

- Local sessions: the host is the desktop binary in `service` mode, on a Unix socket.
- Cloud sessions: the host runs on a cloud machine. The client reaches it through Gateway at `wss://<gateway>/v1/cloud/machines/{id}/connect`.
- The protocol is the same in both cases. Only the hello token and the transport differ.

The protocol number is `1` (`crates/nexus-workbench/src/api.rs:346`).
A client and a host with different numbers do not talk.
New commands, events and fields do not raise the number.
Therefore, ignore unknown fields and unknown events.

Note on paths: some briefs name `apps/desktop/src/service.rs`, `paths.rs` and `code_run.rs`.
These files do not exist.
The real files are `crates/nexus-desktop-sessions/src/service.rs`, `crates/nexus-desktop-services/src/paths.rs` and `crates/nexus-desktop-sessions/src/code_run.rs`.

## 2. The local background service

### 2.1 Two ways the GPUI app runs sessions

The GPUI app (binary `nexus-desktop-gpui`) runs sessions in one of two ways.

- In-process. This is the default.
  The setting "Keep agents running when Nexus quits" is off (`keep_agents_running` in `settings.json`).
  The app holds the store lock `<data>/run/workbench.lock` itself (`StoreOwner`).
  It starts no service (`crates/nexus-desktop-sessions/src/service.rs`, module doc).
- Through the background service. The setting is on.
  The app starts `<app-binary> service <flags>`.
  The service holds the store lock and runs the sessions.
  This works on macOS and Linux only (`crates/nexus-desktop-core/src/service.rs`, `unsupported`).

One process owns the store at a time.
`code_run::start_in` returns None when "Another Nexus app" holds the lock (`crates/nexus-desktop-sessions/src/code_run.rs:459-466`).

What this means for Electron:

- Electron can share sessions with GPUI only through the service.
- When the store lock is held and no service runs, GPUI owns the store in-process.
  The service code calls this `held_in_process` (`crates/nexus-desktop-sessions/src/service.rs`).
  Electron must then show sessions as read-only, or ask the person to quit the GPUI app.
- `code_run::start_with` picks the service when `keep_running()` is true, else in-process (`code_run.rs` around lines 745-760).

### 2.2 The data and config folders

The data folder is `desktop_data_dir` (`crates/nexus-workbench/src/accounts.rs:92`).

| Platform | Data folder |
| --- | --- |
| macOS | `~/Library/Application Support/xyz.nexus.desktop` |
| Linux | `$XDG_DATA_HOME/xyz.nexus.desktop`, else `~/.local/share/xyz.nexus.desktop` |
| Windows | `%APPDATA%/xyz.nexus.desktop` |

The data folder holds `workbench.sqlite3`, `accounts/`, `attachments/`, `instructions/` and `transcripts/`.
The GPUI app also has its own sibling folder named `nexus-desktop-gpui`.

The config folder is `dirs::config_dir()/xyz.nexus.desktop`.
It holds `settings.json` and, on Linux, `vault.json` (`crates/nexus-desktop-services/src/settings.rs:1009`).

`APP_ID` is `"xyz.nexus.desktop"` (`crates/nexus-desktop-sessions/src/service.rs:40`).

### 2.3 The socket path

`crates/nexus-desktop-core/src/service.rs`, `socket()`:

1. If `XDG_RUNTIME_DIR` is set, absolute, and an existing folder: `$XDG_RUNTIME_DIR/xyz.nexus.desktop/service.sock`.
2. Else: `<data>/run/service.sock`. macOS always uses this path.

Use the same rule in Electron.
Otherwise Electron and GPUI start two services on one store.
The second service cannot get the lock, so it fails.

### 2.4 Files the service uses

From `crates/nexus-remote/src/local.rs` and `crates/nexus-host/src/local.rs`:

| File | Meaning |
| --- | --- |
| `<data>/run/host.lock` | Exclusive `flock` while the service runs. It holds the pid as text. |
| `<data>/token` | The hello token. Trim it. It has 32 or more characters. |
| `<data>/service.log` | The service's stderr. Mode `0600`. The launcher truncates it above 1 MiB. |
| `<data>/workbench.sqlite3` | The session store. |
| `<data>/run/workbench.lock` | The store lock. |

The service makes the token at random on its first start, with mode `0600` (`crates/nexus-host/src/files.rs`).

### 2.5 Start the service

The command line is (`crates/nexus-remote/src/local.rs:77-97`):

```text
<program> service --data <dir> --socket <path> --idle-exit <secs> [--worktrees <dir>] [--reviews <dir>] [--app-program <path>]
```

The GPUI launcher fills it in `local_service()` (`crates/nexus-desktop-sessions/src/service.rs:142-163`):

- `program` is the current executable, or `$APPIMAGE` when it is set.
- `command` is `["service"]`.
- `app_program` is the same binary.
- `socket` is the path from section 2.3.
- `idle_exit` is `IDLE_EXIT`, 15 minutes (`crates/nexus-host/src/local.rs:84`).

Electron cannot run its own binary as the service.
Run the GPUI desktop binary with `service`, or run `nexus-host local` (section 2.7).

The launcher steps (`crates/nexus-remote/src/local.rs`):

1. Check whether the service runs. Try a shared lock on `run/host.lock`. `WouldBlock` means it runs (`held()`, lines 283-288).
2. If it does not run, spawn it detached. Use a new process group, stdin and stdout to null, stderr to the log.
3. Poll every 50 ms, for up to 20 s. The service is ready when the lock is held, the socket exists and the token is readable.
4. Connect and send the hello.
5. If the connect fails, stop the service and start it again (`open()`, lines 230-252).

`open()` refuses with "Sign in to Nexus to run Code sessions." when there is no sign-in.

Stop the service with `SIGTERM`.
Wait up to 60 s for the lock to free, then send `SIGKILL`.
The service also stops on `SIGINT` and ignores `SIGHUP`.
To update, stop it and start it again.
The GPUI app checks every 60 s and updates only when no session runs (`update_when_idle`).

The service exits by itself after `--idle-exit` seconds with no client and no busy session (`exit_when_idle`, `crates/nexus-host/src/local.rs`).

### 2.6 Defaults of the service flags

From `crates/nexus-host/src/local.rs:86-157`:

- `--data` and `--socket` are required.
- `--idle-exit` defaults to 15 minutes.
- `--worktrees` defaults to `~/nexus-worktrees`.
- `--reviews` defaults to `~/nexus-reviews`.

### 2.7 `nexus-host local` compared with the desktop binary

`nexus-host local --data <dir> --socket <path> ...` starts the same server (`crates/nexus-host/src/main.rs`).
It lacks some parts that only the desktop binary's `serve()` sets up (`crates/nexus-desktop-sessions/src/service.rs`):

- agent hooks,
- the plan usage probe,
- subsession settings,
- desktop secrets,
- the Antigravity sandbox.

Use the desktop binary in `service` mode for parity.
Use `nexus-host local` only for development.

The service has no sign-in of its own.
It keeps the Gateway token in memory only.
The token comes from the hello or from `host_sign_in`.

## 3. The WebSocket connection

- Transport: a Unix stream socket at the path from section 2.3.
- Upgrade: a normal HTTP/1.1 WebSocket upgrade on that stream. The host uses `tokio_tungstenite::accept_hdr_async`.
- URL path: `/`. The Rust client uses `client_async("ws://localhost/", stream)` (`crates/nexus-remote/src/client.rs:93`).
- Frames: JSON text frames.
- Do not send an `Origin` header. The host refuses any upgrade that has one (`refuse_browsers`, `crates/nexus-host/src/server.rs:926`).

The `Origin` rule has a direct effect on Electron.
A renderer `WebSocket` always sends `Origin`.
Therefore, open the socket in the main process or a utility process.
With the Node `ws` package, use the `ws+unix:` scheme:

```ts
import WebSocket from "ws";
// The part after the second ':' is the request path.
const ws = new WebSocket(`ws+unix://${socketPath}:/`);
```

Not confirmed: `ws` sends no `Origin` unless you set the `origin` option. Check the request in a test.

Time limits in `crates/nexus-host/src/server.rs`:

- `HELLO_TIMEOUT` is 10 s (line 66). Send the hello at once.
- `WRITE_STALL` is 30 s (line 70). The host drops a client that reads nothing for this time.
- A client that falls too far behind the push queue is closed with code `Again` (1013).
  The reason is "Too far behind: reconnect and catch up."
  Reconnect and do the catch-up of section 7.

## 4. Hello

### 4.1 The client hello

The first frame from the client:

```json
{
  "hello": {
    "token": "<contents of <data>/token, trimmed>",
    "protocol": 1,
    "clientFeatures": ["active-secret-grants"],
    "signIn": {
      "gateway": "https://api.nexus.inc",
      "token": "<the person's Gateway token>",
      "scope": "https://api.nexus.inc|<org>",
      "deviceKey": "<optional>",
      "mcp": "<optional, see below>",
      "accounts": [],
      "clientFeatures": ["service-secret-files"]
    }
  }
}
```

Fields of `HelloBody` (`crates/nexus-host/src/server.rs:315`):

| Field | Type | Notes |
| --- | --- | --- |
| `token` | string | Required. The host checks it for a local peer only. |
| `protocol` | number | Required. Must be `1`. |
| `clientFeatures` | string[] | Optional, default `[]`. |
| `signIn` | object | Optional. `DesktopHello`, line 325. |

`signIn` is `DesktopHello`.
It flattens one `HelloSession` and adds its own `clientFeatures` (line 325).
`HelloSession` is untagged (line 334), so its shape decides the variant:

1. Signed in: `SignInBody` (line 351): `{gateway, token, scope, deviceKey?, mcp?, accounts?}`.
2. Local, signed out: `{localMcp, accounts}`.
3. Local, account pending: `{localAccountPendingMcp, accounts}`.

The service accepts variants 2 and 3 only for a local peer with the local-providers opt-in on.
Otherwise it refuses with "This Nexus host cannot start a session without a sign-in." (`server.rs:1053-1058`).

The GPUI app builds the signed-in body in `sign_in()` (`crates/nexus-desktop-sessions/src/code_run.rs:2378-2405`):

- `gateway` is the client's base URL (section 12.4).
- `token` is the client's API key, the Gateway token.
- `scope` is `"<gatewayUrl>|<org>"` (`apps/desktop/src/workspace/runs.rs:68`).
- `deviceKey` is set only when session sync is on.
- `mcp` comes from `crate::mcp::for_service`. Its type is `mcp_servers::Handed`. Not confirmed: the exact JSON. Omit it at first.
- `accounts` comes from `account_choices`. Its type is `Vec<accounts::Choice>`. Omit it or send `[]` at first.
- It returns None for the local scope `"|"` and the unscoped scope `""` (`session_scope.rs`).

Two `clientFeatures` lists exist, and they mean different things:

- `hello.clientFeatures: ["active-secret-grants"]` asks for the active secret grant controls (`ACTIVE_FEATURE`, `crates/nexus-remote/src/machine.rs`).
- `hello.signIn.clientFeatures: ["service-secret-files"]` tells the service that the client answers `host:app_call` pushes (`SERVICE_FEATURE`). Only a local peer of the service gets those pushes (`server.rs:1039-1046`).

Send `service-secret-files` only when Electron answers `host:app_call` with `host_app_reply`.
Otherwise the agents' calls of app tools wait for an answer that does not come.

The service refuses a local scope in `sign_in()` with "Choose a Nexus organization to sign in to." (`server.rs:718-745`).

### 4.2 The host's answer

On success (`server.rs:1217`):

```json
{ "hello": { "version": "0.x.y", "protocol": 1, "machine": "<name>", "org": "<org or null>", "features": ["..."] } }
```

This is `HostInfo` (`crates/nexus-workbench/src/api.rs:350`).
`features` is left out when it is empty.
The host removes `active-secret-grants` from `features` when this client may not use the controls.

On failure the host sends one error frame, then closes with code 1008 (Policy) and reason `refused` (`server.rs:1193-1201`):

```json
{ "error": "Wrong token." }
```

The error texts are:

- "Wrong token."
- "Say hello first."
- "Say hello first, with the token."
- "No hello in time."
- "This Nexus host speaks protocol 1, not N: update it."
- "This Nexus host cannot start a session without a sign-in."
- A refusal from `sign_in()`, such as "Choose a Nexus organization to sign in to."

The protocol error also carries the host's `hello` info, so the client can offer an update:

```json
{ "error": "This Nexus host speaks protocol 1, not 2: update it.", "hello": { "version": "...", "protocol": 1, "machine": "...", "org": null } }
```

The host subscribes the client to pushes before it answers the hello (`server.rs:1186`).
Therefore, pushes can arrive while the client does its first reads.

## 5. Requests, replies and pushes

### 5.1 Request

`Request` (`crates/nexus-workbench/src/api.rs:366`):

```json
{ "id": 7, "call": "wb_overview", "args": {} }
```

- `id` is an unsigned 64-bit number. The client picks it. Use a counter.
- `call` is the command name.
- `args` defaults to `null`.

### 5.2 Reply

`Reply` (`api.rs:375`) carries the same `id` and one of two keys:

```json
{ "id": 7, "ok": { } }
{ "id": 7, "error": "Text for the person." }
```

The `ok` value can be `null`.
The host runs each request in its own task.
Replies arrive in the order the calls finish, not the order they were sent.
Match replies by `id`.

A frame that is not a request gets `{"error": "Not a request: ..."}` with no `id`.

### 5.3 Push

`Push` (`api.rs:391`):

```json
{ "event": "wb:thread", "payload": { } }
```

A frame with `event` is a push.
A frame with `id` is a reply.
A frame with `hello` or a top-level `error` and no `id` is a hello answer or a refusal.

### 5.4 TypeScript sketch

```ts
type Hello = { hello: { version: string; protocol: number; machine: string; org: string | null; features?: string[] } };
type Reply = { id: number; ok: unknown } | { id: number; error: string };
type Push = { event: string; payload: unknown };
type Refusal = { error: string; hello?: Hello["hello"] };
type Incoming = Hello | Reply | Push | Refusal;
```

## 6. Push events

The workbench sends `Emit` values (`crates/nexus-workbench/src/lib.rs:577-621`).
The hub sends a push only when a client is connected.

| Event | Payload | When |
| --- | --- | --- |
| `wb:event` | `StoredEvent` (section 9.9) | A session event was stored. |
| `wb:delta` | `Delta` (section 9.10) | Streaming text. Not stored. |
| `wb:thread` | `ThreadSummary` (section 9.3) | A session's summary changed. |
| `wb:projects` | `Project[]` | The project list changed. |
| `wb:plan` | `PlanReport` | The agent plan usage changed. Not confirmed: shape. |
| `wb:app_action` | `Notice` | An agent ran an app action. Not confirmed: shape. |
| `wb:send_step` | `{threadId, step: {kind, count?}}` | Progress of a send. |

`wb:send_step` `kind` values: `starting`, `plan_usage`, `stopping`, `subsessions`.

Host pushes (`crates/nexus-host/src/server.rs`):

| Event | Notes |
| --- | --- |
| `host:app_call` | An agent calls an app tool. Only for clients with `service-secret-files`. Answer with `host_app_reply`. |
| `host:app_run_ended` | An app run ended. |
| `host:app_window` | An agent asks for an app window. |
| `host:browser` | The agent browser has a new frame or state. |
| `host:secrets_changed` | Payload `null`. Read `host_active_secrets` again. |

For a minimal app, handle `wb:event`, `wb:delta`, `wb:thread` and `wb:projects`.
Ignore the rest.

## 7. Catch-up after a reconnect

Every stored event has a `seq` per session.
It starts at 1 and has no gaps (`StoredEvent`, `crates/nexus-workbench/src/event.rs:1406`).

The Rust client does this (`crates/nexus-remote/src/machine.rs`, lines 9-13 and 750-780):

1. Keep the highest `seq` per open session.
   Count events read through `wb_thread_events` and `wb_thread_page` too (lines 528-545).
2. After a reconnect and a new hello, call `wb_thread_events {threadId, afterSeq}` for each open session.
3. Only then forward live `wb:event` pushes.
4. Drop each event with a `seq` at or below the kept value.

`wb:delta` is not stored.
After a read of the log, the host sends the whole text of the open draft again.
Therefore, a reconnect does not lose a half-written reply.

Call `wb_overview` or `wb_threads` again after a reconnect to refresh the session list.

## 8. Commands for the core flows

The full list is `COMMANDS` (`crates/nexus-workbench/src/api.rs:202-342`).
It has about 150 commands.
This section covers the ones a minimal app needs.
All argument names are camelCase.

### 8.1 `wb_overview`

Args: none (`null` or `{}`).

Ok: `Overview` (`api.rs:84`):

```json
{
  "projects": [ "Project" ],
  "threads": [ "ThreadSummary" ],
  "agents": [ "AgentInfo" ],
  "persistent": true,
  "agentSubscriptions": true,
  "features": ["..."],
  "executionIdentities": [ ],
  "runFacts": { }
}
```

`features` is left out when empty.
Not confirmed: the shapes of `executionIdentities` and `runFacts`. Ignore them at first.
The host waits up to 3 s for organization data (`OVERVIEW_ORG_TIMEOUT`).

### 8.2 `wb_threads`

Args: none.
Ok: `ThreadSummary[]`.
It reads the local store only and makes no Gateway call.

### 8.3 `wb_agent_models`

Args: none.
Ok: `AgentInfo[]` (`api.rs:69`):

```json
{ "agent": "claude", "path": "/usr/local/bin/claude", "version": "2.1.0", "models": [ "Model" ], "problem": "..." }
```

`path` and `version` can be `null`.
`models` and `problem` are left out when absent.

`Model` (`crates/nexus-local-agents/src/models.rs:7`, used as `crate::agent_models::Model`):

```json
{ "id": "claude-opus-4-1", "name": "Opus 4.1", "efforts": ["low", "medium", "high"], "resolvedId": "...", "fast": true }
```

`resolvedId` and `fast` are optional.

### 8.4 `wb_project_add`

Args: `{ "path": "~/code/app", "own": true }`.
`own` is optional.
The host expands a leading `~`.
Ok: `Project`.

### 8.5 `wb_project_default`

Args: none.
The host makes `~/nexus`, trusts it, and adds it as a project.
Ok: `Project`.

### 8.6 `wb_dirs`

Args: `{ "path": "/Users/me/code" }`.
Use it for a folder picker that runs through the host.

Ok: `Dirs`:

```json
{
  "path": "/Users/me/code",
  "branch": "main",
  "projectId": "prj_1",
  "dirs": [ { "name": "app", "branch": "main", "projectId": "prj_1" } ],
  "truncated": true
}
```

`branch`, `projectId` and `truncated` are optional.

### 8.7 `wb_session_start_preference`

Args: `{ "projectId": "..." }`.
Ok: `"ask"`, `"new"` or `"here"`.
It says whether a new session starts in a new worktree, in the project folder, or asks.

### 8.8 `wb_thread_create`

Args: `CreateArgs` (`api.rs:118`):

| Field | Type | Required | Notes |
| --- | --- | --- | --- |
| `requestId` | string | no | Send a UUID. A retry with the same id gets the same session. Not confirmed: dedup rule. |
| `projectId` | string | yes | |
| `agent` | string | yes | A built-in agent id, section 9.1. |
| `model` | string or null | yes, nullable | `null` means the agent's default. |
| `permissionMode` | string | yes | Section 9.1. |
| `effort` | string or null | yes, nullable | `null` means the model's default. |
| `fast` | boolean | no | |
| `via` | string | yes | `nexus` or `subscription`. |
| `provider` | string | no | A provider instance id. |
| `text` | string | yes | The first message. |
| `images` | `Image[]` | yes | No default. Send `[]`. |
| `files` | `FileInput[]` | no | Default `[]`. |
| `worktree` | `WorktreeArgs` or null | yes, nullable | `null` runs in the project folder. |
| `orchestration` | boolean | no | |
| `name` | string | no | |

`WorktreeArgs` (`api.rs:105`): `{ "branch"?, "base"?, "review"?: number, "branchPrefix"? }`.
Send `{}` for a new worktree with a branch name from the first message.

`check_legacy_create` refuses a `profileId` field and any agent that is not built in (`api.rs`).

Ok: `ThreadSummary`.

Example:

```json
{
  "id": 12,
  "call": "wb_thread_create",
  "args": {
    "requestId": "3f1c...",
    "projectId": "prj_1",
    "agent": "claude",
    "model": null,
    "permissionMode": "auto",
    "effort": null,
    "via": "subscription",
    "text": "Fix the failing test in src/lib.rs",
    "images": [],
    "worktree": {}
  }
}
```

`wb_thread_create_bound` takes the same args plus `source: {scope, identity?}` (`StartAuthority`).
The GPUI engine uses it through the service when it has a source authority (`engine.rs:1185-1200`).
For Electron, `scope` is the scope string of section 4.1.
Not confirmed: when plain `wb_thread_create` is enough. Use `wb_thread_create_bound` when signed in, to match GPUI.

### 8.9 `wb_send` and `wb_send_files`

Args: `SendArgs` (`api.rs:764`):

```json
{ "threadId": "thr_1", "text": "Now run the tests", "images": [], "files": [], "queued": false, "messageId": "uuid" }
```

- `images` is required. Send `[]`.
- `files` defaults to `[]`.
- `queued: true` waits for the running turn to end. Without it the message joins the running turn.
- `messageId` makes the send safe to retry.

Ok: `null`, or `{ "messageId": "..." }` when `messageId` was given (`send_once`, `api.rs` around line 2873).

`wb_send_files` is an alias of `wb_send`.
The GPUI engine calls `wb_send_files`.

Large files go up first in pieces with `wb_attachment_chunk`.
`FileInput` then names the upload (section 9.8).

### 8.10 `wb_approve`

Args: `ApproveArgs` (`api.rs:792`):

```json
{ "threadId": "thr_1", "requestId": "req_1", "decision": "allow", "message": null, "suggestion": 0, "answers": {} }
```

- `decision`: `allow`, `allowSession`, `deny` or `expired`.
- `message`: optional. A reason sent to the agent with a deny.
- `suggestion`: optional. An index into the approval's `suggestions`.
- `answers`: optional. Answers to an agent's question form, as an object.

Ok: `null`.
Take `requestId` from the `approval` event.

### 8.11 `wb_thread_events`

Args: `EventsArgs` (`api.rs:741`): `{ "threadId": "thr_1", "afterSeq": 0 }`.
Ok: `StoredEvent[]`, every event after `afterSeq`.

### 8.12 `wb_thread_page`

Args: `PageArgs` (`api.rs:748`): `{ "threadId": "thr_1", "beforeSeq": 500, "limit": 100 }`.
`beforeSeq` and `limit` are optional.
Without `limit` the host returns every event before `beforeSeq`.

Ok: `EventsPage` (`crates/nexus-workbench/src/page.rs:19`):

```json
{ "events": [ "StoredEvent" ], "carried": [ ], "more": true }
```

Not confirmed: the meaning of `carried`. The name suggests older events that the page carries so it can draw, such as a pending approval.

Use `wb_thread_page` to open a long session from the end.
Use `wb_thread_events` for catch-up.

### 8.13 `wb_thread_stream`

Args: `{ "threadId": "thr_1", "afterSeq": 0 }`. `afterSeq` must be 0 or more.

Ok: `Snapshot` (`crates/nexus-workbench/src/stream_snapshot.rs:17`):

```json
{
  "threadId": "thr_1",
  "summary": "ThreadSummary",
  "incarnation": "...",
  "revision": 42,
  "throughSeq": 300,
  "events": [ "StoredEvent" ],
  "more": false,
  "messages": [ { "id": "msg_1", "parent": null, "text": "partial reply" } ]
}
```

`events` holds at most 256 events after `afterSeq`.
`more` is true when more remain.
`messages` holds the drafts that stream now.
`incarnation` is optional.

### 8.14 `wb_interrupt`

Args: `{ "threadId": "thr_1" }`.
Ok: `null`.
It stops the running turn and keeps the session.

### 8.15 `wb_stop`

Args: `StopArgs` (`api.rs:605`): `{ "threadId": "thr_1", "restart": false }`.
`restart` defaults to `false`.
Ok: `null`.
It stops the agent process.

### 8.16 `wb_thread_update`

Args: `UpdateArgs` (`api.rs:171`).
Only `threadId` is required.
Send only the fields to change.

| Field | Type |
| --- | --- |
| `title`, `name` | string |
| `model`, `effort` | string. An empty string resets to the default. |
| `permissionMode` | string |
| `fast`, `archived`, `orchestration`, `pinned` | boolean |
| `continueAtReset`, `keepListed`, `settled` | boolean |
| `snoozedUntil` | number, unix ms |
| `account` | string |

Ok: `ThreadSummary`.

### 8.17 `wb_thread_delete`

Args: `{ "threadId": "thr_1", "discardUncommitted": false, "offerDiscardUncommitted": true }`.
Both flags are optional.

Ok: `null` when everything went.
Otherwise a string that says what stayed, such as a kept worktree.

The error "Discard uncommitted changes to delete this worktree." asks for confirmation.
Show it, then call again with `discardUncommitted: true`.

## 9. Shared types

All types are in `crates/nexus-workbench/src/event.rs` unless noted.
Field names are camelCase.

### 9.1 Enum values

| Type | Line | Values |
| --- | --- | --- |
| `SessionAgent` | 16 | `claude`, `codex`, `nexus`, `antigravity`, `opencode`, `grok` |
| `PermissionMode` | 179 | `default`, `auto`, `acceptEdits`, `plan`, `bypassPermissions` |
| `Via` | 240 | `nexus`, `subscription` |
| `ThreadStatus` | 264 | `idle`, `starting`, `running`, `approval`, `interrupted`, `error` |
| `Effort` | `crates/nexus-local-agents/src/models.rs:26` | `none`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`, `ultra` |
| `Decision` | 903 | `allow`, `allowSession`, `deny`, `expired` |
| `TurnStatus` | 913 | `completed`, `interrupted`, `error` |

Notes:

- `opencode` and `grok` exist only behind build features. `acp` exists but is not serialized for a client.
- `starting`, `running` and `approval` count as busy.
- `nexus` as `Via` means Nexus pays with credits. `subscription` means the person's own agent plan.
- Not every agent supports every mode or effort. Read `efforts` from the model list.

### 9.2 `Project` (line 307)

```json
{
  "id": "prj_1",
  "name": "app",
  "path": "/Users/me/code/app",
  "branch": "main",
  "remotes": [ ],
  "host": "...",
  "addedAt": 1734480000000,
  "orchestration": false,
  "pinned": false,
  "archived": false
}
```

Optional: `remotes`, `host`, `orchestration`, `pinned`, `archived`.
Not confirmed: `addedAt` is unix ms.

### 9.3 `ThreadSummary` (line 473)

Main fields for a minimal app:

| Field | Type | Notes |
| --- | --- | --- |
| `id` | string | |
| `projectId` | string | |
| `title` | string | |
| `name` | string | Optional. A name the person set. |
| `agent` | string | `SessionAgent`. |
| `model` | string or null | |
| `permissionMode` | string | |
| `effort` | string or null | |
| `fast` | boolean | Optional. |
| `via` | string | |
| `provider` | string | Optional. |
| `account` | string or null | |
| `status` | string | `ThreadStatus`. |
| `costUsd` | number | |
| `nexusSessions` | array | |
| `contextTokens`, `contextWindow` | number | |
| `createdAt`, `updatedAt` | number | unix ms. Not confirmed: unit. |
| `archived` | boolean | |
| `pinned` | boolean | Optional. |
| `worktree` | `Worktree` or null | |
| `pending` | `Pending` | Optional. Changes that apply at the next turn. |

Other optional fields: `listedAt`, `actedAt`, `pullRequests`, `capabilities`, `startedMode`, `parentThreadId`, `sourceThreadId`, `sideChat`, `spawnedBy`, `groupId`, `depth`, `waitsOn`, `startChoices`, `actionRequests`, `inBackground`, `background`, `wake`, `limited`.
The flattened `Aside` adds `snoozedUntil`, `settledAt`, `settledBy`, `keepListed` and `mergedHead`.

A subsession has `parentThreadId`.
Show it under its parent, or hide it in a minimal app.

### 9.4 `Worktree` (line 337)

```json
{ "path": "...", "branch": "nexus/fix-test", "base": "main", "removed": false, "pullRequest": null, "pullRequests": [], "review": null, "changes": null }
```

Optional: `pullRequests`, `review`, `changes`.

### 9.5 `Pending` (line 861)

`{ "permissionMode"?, "model"?, "effort"?, "fast"? }`.

### 9.6 `Image` (line 884)

`{ "mediaType": "image/png", "data": "<base64>", "name": "shot.png" }`. `name` is optional.

### 9.7 `PermissionSuggestion` (line 894)

`{ "type": "...", "label": "Always allow npm test", "raw": { } }`.

### 9.8 `FileInput` (`crates/nexus-workbench/src/attachments.rs:28`)

`{ "name": "notes.txt", "data": "<base64>", "upload": "<upload id>" }`.
Send `data` for a small file, or `upload` after `wb_attachment_chunk` for a large one.
Not confirmed: the size limit for inline `data`.

### 9.9 `StoredEvent` (line 1406)

```json
{ "threadId": "thr_1", "seq": 17, "at": 1734480000000, "event": { "kind": "text", "id": "m1", "text": "Done.", "parent": null } }
```

### 9.10 `Delta` (line 1444)

`{ "threadId", "id", "text", "parent", "offset"? }`.

Apply a delta to the draft with the same `id`:

| `offset` | `text` | Action |
| --- | --- | --- |
| absent | not empty | Replace the whole draft. |
| `n` | not empty | Keep the first `n` UTF-16 units, then append `text`. |
| present | empty | No change. |
| absent | empty | Remove the draft. |

The final `text` event with the same `id` replaces the draft.
JavaScript strings count UTF-16 units, so `draft.slice(0, n) + text` is correct.

The host sends deltas per paragraph by default.
The person's "Show replies" setting can change this to per word or whole replies (`crates/nexus-workbench/src/reply_stream.rs`).

## 10. Session events (`WbEvent`)

`WbEvent` (`event.rs:1036`) is internally tagged by `kind`.
Variant and field names are camelCase.
An unknown kind reads as a `notice` with the text "An event this version of Nexus cannot show."
Do the same in Electron.

`parent` is the id of the tool call that a subagent runs under, or `null` at the top level.

| `kind` | Fields | Show as |
| --- | --- | --- |
| `user` | `text`, `images?`, `from?`, `inboxIds?` | The person's message. `from` is `{kind: "session", threadId, title}` for a message from another session. |
| `session` | `nexusSessionId`, `nativeId`, `model`, `via`, `resumed` | Hidden. The agent process started. |
| `turnStart` | `turnId` | Start a working indicator. |
| `text` | `id`, `text`, `parent` | An agent reply. Replaces the draft with this `id`. |
| `thinking` | `id`, `text`, `parent` | Agent reasoning, folded. |
| `tool` | `id`, `name`, `input`, `parent` | A tool call. |
| `toolResult` | `id`, `output`, `images?`, `isError`, `truncated`, `parent?` | The result of tool call `id`. |
| `approval` | `requestId`, `toolUseId`, `tool`, `input`, `description`, `suggestions`, `parent?` | A question that blocks work. Answer with `wb_approve`. |
| `approvalResolved` | `requestId`, `decision`, `message` | Close the approval card. |
| `usage` | `model`, `inputTokens`, `outputTokens`, `cacheReadTokens`, `cacheWriteTokens`, `cacheWrites?`, `costUsd`, `parent?` | Hidden, or a cost line. |
| `turnEnd` | `turnId`, `status`, `costUsd`, `durationMs`, `error`, `cursor?` | Stop the working indicator. Show `error` when set. |
| `notice` | `text`, `noticeKind?` | A short system line. |
| `error` | `text`, `detail` | An error line. |
| `setup` | `id`, `command`, `status`, `output`, `exitCode`, `durationMs` | The project setup script. |
| `modeChanged` | `agent`, `mode`, `text` | A mode line. |

Other kinds a minimal app can skip or show as a plain line:
`inboxSent`, `inboxEdited`, `inboxState`, `agentSwitched`, `watchTurn`, `task`, `backgroundTasks`, `connection`, `commands`, `queueCancel`, `queueEdit`, `queueMove`, `queueSteer`, `queueNoticeHold`, `read`, `queueDelivered`, `queueDropped`, `revert`, `rewind`, `voiceCall`, `receipt`.

`commands` carries the agent's slash commands, for the composer's `/` menu.

To decide whether an approval is still open, look for an `approvalResolved` with the same `requestId`.
`ThreadSummary.status` is `approval` while one is open.

## 11. Host calls

The host answers these calls itself, before the workbench (`crates/nexus-host/src/server.rs:431-606`).

| Call | Args | Ok | Use |
| --- | --- | --- | --- |
| `host_status` | none | object | Busy sessions and idle state. |
| `host_sign_in` | `SignInBody` | `null` | New Gateway token or organization. |
| `host_folder` | Not confirmed | string path | A session's folder on this computer, for "Open in". |
| `host_app_reply` | Not confirmed | | The answer to a `host:app_call`. |
| `host_active_secrets` | none | Not confirmed | The active secret grants. |
| `host_revoke_secrets` | Not confirmed | | Revoke grants. |
| `host_keep_awake` and its set call | | | Keep the computer awake while sessions run. |
| `host_reserve` | | | Hold the host while setup runs. |
| `host_terminal` | | | A terminal on the host. |
| `host_browser_frame` | | | The agent browser. |
| `host_provision` | `HostProvision` | report | Cloud setup. Section 14.4. |

`host_status` (`server.rs:776-806`) returns the `HostInfo` fields plus:

```json
{
  "sessions": [ { "id": "thr_1", "title": "Fix test", "status": "running" } ],
  "activeWork": 1,
  "holds": [ ],
  "runningTurns": 1,
  "liveScopes": [ ],
  "idleSince": null,
  "interactedAt": 1734480000000
}
```

`sessions` lists busy sessions only.
`idleSince` is `null` while work runs.
Not confirmed: the types of `holds` and `liveScopes`.

`host_sign_in` sets the scope, applies the accounts and ends sessions of a lost scope.
Call it after an organization switch with the new token and scope.
A server host refuses it: it signs in with `nexus-host login`.

## 12. Sign-in to Gateway

### 12.1 Device flow

From `crates/nexus-client/src/device.rs` and `crates/nexus-desktop-gateway/src/lib.rs:1837-1960`.

1. `POST {gateway}/v1/auth/device` with body:

   ```json
   { "client": "Nexus for desktop on <computer name>", "client_id": "<desktop client id>" }
   ```

   The label comes from `crates/nexus-desktop-gateway/src/lib.rs:1853`.
   The desktop client id comes from the build environment `DESKTOP_CLIENT_ID`, with the fallback `nxc_unregistered`.
   The CLI uses `nxc_cli`.

2. The answer holds `user_code`, `device_code`, `verification_uri_complete`, `interval` and `expires_in`.
   Without `verification_uri_complete`, use `{uiUrl}/device?code=<user_code>`.
   Open that URL in the person's browser and show `user_code`.

3. Poll `POST {gateway}/v1/auth/token` every `interval` seconds with:

   ```json
   { "device_code": "<device_code>", "grant_type": "urn:ietf:params:oauth:grant-type:device_code" }
   ```

4. Read the answer:

   | Answer | Action |
   | --- | --- |
   | 400 `authorization_pending` | Poll again. |
   | 400 `slow_down` | Use the new `interval`, then poll again. |
   | 400 `access_denied` | Stop. The person refused. |
   | 400 `expired_token` | Stop. Start again. |
   | 429 | Slow down, then poll again. |
   | 502, 503, 504 | Treat as pending. |
   | 200 | The grant. |

5. The grant holds `access_token`, `tenant` (slug or id), `user`, `role` and `expires_at`.

There is no refresh token.
The token lives until it is revoked.
If the person cancels after a grant, revoke it with `POST /v1/auth/logout` and body `{}`.

Not confirmed: the exact field names of the 400 body. The Rust client reads the OAuth `error` field. Check `device.rs` before you code the parser.

### 12.2 Headers on Gateway calls

From `crates/nexus-client/src/client.rs:317-342`:

- `authorization: Bearer <token>`
- `x-nexus-client: desktop/<version>` (`CLIENT_HEADER`, `crates/nexus-client/src/lib.rs:128`)
- `content-type: application/json` on a body
- `idempotency-key: <key>` on calls that must not repeat, such as a session start
- `cache-control: no-store` on some reads
- `user-agent` when set

Not confirmed: whether Gateway checks the `x-nexus-client` value. Send `desktop/<version>` to match GPUI, or agree on a new value such as `desktop-electron/<version>` with the Gateway owners.

### 12.3 Token storage

From `crates/nexus-credentials/src/desktop_sign_in.rs` and `crates/nexus-desktop-core/src/secrets.rs`.
The store key is service `xyz.nexus.desktop`, account `<gateway URL>`.
The value is the raw token string.

| Platform | Store |
| --- | --- |
| macOS | Keychain. GPUI uses service `xyz.nexus.desktop-gpui` and copies from `xyz.nexus.desktop` once. |
| Linux | By default a file: `~/.config/xyz.nexus.desktop/vault.json`, a JSON map from Gateway URL to token. With `NEXUS_DESKTOP_LINUX_KEYRING` set, the Secret Service. |
| Windows | Credential Manager. With `NEXUS_DESKTOP_AGENT_SANDBOX`, a sealed `vault.bin` under `%LOCALAPPDATA%/nexus-desktop-gpui/sealed`. |

Overrides:

- `NEXUS_DESKTOP_KEYCHAIN`: `memory`, `os` or `file`.
- `NEXUS_DESKTOP_KEYCHAIN_SERVICE`: another service name.

The device key uses account `<gateway>#e2e-device` (`nexus_desktop_core::device_key::account`).

The old Gateway `https://api.nexus.xyz` is read as `https://api.nexus.inc`.

To share the sign-in with GPUI on macOS, read service `xyz.nexus.desktop-gpui`.
On Linux, read `vault.json`.
Electron's `safeStorage` cannot read either of these.
Use a keychain module such as `keytar`, or ask the person to sign in again.
This is a product decision (section 16).

### 12.4 Gateway URL and UI URL

From `crates/nexus-desktop-services/src/settings.rs:1082-1100`.
The Gateway URL is the first of:

1. a locked managed URL,
2. `gatewayUrl` in `settings.json`,
3. the managed URL,
4. `NEXUS_URL`,
5. `https://api.nexus.inc`.

Trim a trailing `/`.
`settings.json` also holds `org`, the current organization.

The UI URL is the managed value, then `uiUrl` in settings, then `NEXUS_UI_URL`, then `<gateway>/app`.

### 12.5 API key sign-in

GPUI also accepts a pasted API key.
It keeps the key only when `GET /v1/tenants/me` accepts it (`crates/nexus-desktop-gateway/src/lib.rs:2035-2060`).
A 401 or 403 shows "That key didn't work. Check it and try again."

## 13. User, organizations and switching

Paths (`crates/nexus-client/src/account.rs:11-43`):

| Path | Method | Use |
| --- | --- | --- |
| `/v1/tenants/me` | GET | The current organization and person. |
| `/v1/orgs` | GET | The person's organizations. |
| `/v1/orgs/switch` | POST | Switch organization. |
| `/v1/auth/whoami` | GET | Who the token belongs to. |
| `/v1/auth/logout` | POST | Revoke the token. |
| `/v1/auth/tokens` | GET | The person's tokens. |
| `/v1/cloud/account` | GET | Cloud machine access. |

Switching (`crates/nexus-desktop-gateway/src/lib.rs:2673-2693`):

1. `POST /v1/orgs/switch` with `{ "org": "<org id>" }`.
2. The answer has `{ "token": "<new token>" }`. An empty token is an error: "Gateway didn't answer a token for that organization."
3. Save the new token under the same Gateway URL key.
4. Call `host_sign_in` with the new token and the scope `"<gateway>|<org>"`.
5. Reload the overview.

A switch replaces the token.
The old organization's token is not kept on disk.

Not confirmed: the response shapes of `/v1/tenants/me`, `/v1/orgs` and `/v1/auth/whoami`.
They are read as loose JSON in `crates/nexus-desktop-gateway/src/lib.rs` around line 802.
Use Gateway's OpenAPI contract for exact shapes.

## 14. Cloud sessions through the Gateway relay

### 14.1 Overview

A cloud machine's host opens a WebSocket to Gateway when it boots.
The app opens another one.
Gateway joins the two and passes every frame as it is (`crates/nexus-remote/src/relay.rs:1-9`).
Both ends then speak this protocol.

Note: `docs/engineering/rules.md` says cloud session code follows a spec that maintainers keep.
Open a GitHub issue before you change `crates/nexus-host`, `crates/nexus-cloud` or the cloud folders.

### 14.2 Machines

From `crates/nexus-cloud/src/desktop/gateway.rs`. All calls use the person's Gateway token.

| Call | Use |
| --- | --- |
| `GET /v1/cloud/machines` | List machines in the current organization (line 382). |
| `GET /v1/cloud/machines/{id}` | One machine (line 423). |
| `POST /v1/cloud/machines/{id}/wake` with `{}` | Wake it (line 473). |
| `POST /v1/cloud/machines/{id}/sleep` with `{}` | Put it to sleep (line 478). |
| `DELETE /v1/cloud/machines/{id}` | Delete it (line 489). |
| `GET /v1/cloud/machines/{id}/history/{thread}/events` | A session's history, awake or asleep (`crates/nexus-client/src/agent_routes.rs:391`). |

The list answer is an array, or an object with `machines` or `data` (`machines_of`, line 248).
A machine (`GatewayMachine::from_json`, line 133):

```json
{
  "id": "cm_1",
  "name": "Cloud",
  "sessionId": "cs_...",
  "title": "Fix test",
  "provider": "boat",
  "size": "standard",
  "vcpu": 4,
  "memoryGB": 16,
  "state": "ready",
  "error": null,
  "createdAt": 1734480000000,
  "sleepingSince": null,
  "queuedUntil": null,
  "stopReason": null,
  "hostOnline": true
}
```

`state` values: `queued`, `creating`, `ready`, `sleeping`, `stopping`, `failed`.
Treat an unknown state as starting.
`hostOnline` says whether the machine's host is connected to Gateway.
A missing `hostOnline` means an old Gateway with SSH access only. Electron does not need that path.

A 503 with code `cloud_unavailable` means this Gateway has no cloud provider.

### 14.3 Start a cloud session

`POST /v1/sessions` (`crates/nexus-cloud/src/desktop/sessions.rs:51-86`):

```json
{
  "agent": "claude",
  "model": null,
  "permissionMode": "auto",
  "effort": null,
  "prompt": "Fix the failing test",
  "title": "Fix test",
  "idempotencyKey": "<uuid>",
  "payer": "nexus",
  "projectId": "prj_...",
  "appCreationId": "<uuid>",
  "hostVersion": "0.x.y"
}
```

- Name a Gateway project with `projectId`, or one repository with `repo` (`owner/name`), or neither for an empty workspace.
- `payer` is `nexus` (credits) or `plan` (the person's own plan).
- `idempotencyKey` stays the same on a retry. The client also sends it as the `idempotency-key` header.
- `appCreationId` is optional. With it, Gateway waits for the app to create the session's thread with the first message and its files. Without it, Gateway starts the thread with `prompt`.
- `hostVersion` is optional. Gateway holds the first turn until the machine's host reports that version.
- A person's own GitHub token can go in a header (`nexus_credentials::person_github::TOKEN_HEADER`). Without it, Gateway uses the GitHub connection saved in Nexus, or refuses with 409 `github_connection_required`.

The answer is a `Session` (`crates/nexus-client/src/sessions.rs:67`):

```json
{
  "id": "cs_...",
  "state": "starting",
  "title": "Fix test",
  "error": null,
  "repo": "owner/name",
  "agent": "claude",
  "model": null,
  "payer": "nexus",
  "threadId": null,
  "location": null,
  "machine": { "id": "cm_1" },
  "appCreationId": "<uuid>"
}
```

`state` values: `starting`, `running`, `stopped`, `failed`. An unknown value reads as `starting`.
`stopped` and `failed` are final.
`machine` has the machine object of section 14.2 once Gateway names one.

Other session calls: `GET /v1/sessions/{id}` and the stop call in `sessions::stop`.
Not confirmed: the stop path. Read `crates/nexus-client/src/sessions.rs:207`.

### 14.4 Connect to the machine's host

The connect steps (`crates/nexus-cloud/src/desktop/mod.rs`, `relay()`, around lines 2906-2990):

1. `GET /v1/cloud/machines/{id}`.
2. If `state` is not `ready`, call `wake` and poll until it is.
3. Poll until `hostOnline` is true.
4. Open the WebSocket (`RelayLink`, `crates/nexus-remote/src/relay.rs:211-231`):

   ```text
   GET wss://<gateway host>/v1/cloud/machines/{id}/connect
   authorization: Bearer <the person's Gateway token>
   x-nexus-client: desktop/<version>
   user-agent: <optional>
   ```

   An `https://` Gateway becomes `wss://`.
   Plain `ws://` works for a loopback host only.
   The connect, TLS handshake and upgrade have 20 s together.

5. Send the hello with an empty token: `{"hello": {"token": "", "protocol": 1}}`.
   Gateway already checked the person, so the host does not check the token (`server.rs:26-28`, `Peer::Relayed`).
   Send no `signIn`.
6. Call `host_provision` with the machine setup, before other calls.
   GPUI skips this for `provider: "own"`, a person's own server.
7. Use the `wb_*` calls as on the local service.

A refusal before the upgrade has an HTTP status and `{ "error": { "code", "message" } }` (`relay.rs:78-95`).
Codes: `host_offline`, `too_many_streams`, `not_machine_token`.
Retry on no answer, 5xx, 408, 409 and 429.
On 401 or 403, ask the person to sign in again.

Keep the link alive:

- Send a WebSocket ping every 20 s (`PING`, `relay.rs:28`). Cloudflare closes a connection that is idle for 100 s.
- Treat 70 s with no frame as a lost connection (`SILENCE`, `relay.rs:31`). Reconnect and catch up.

`HostProvision` (`crates/nexus-workbench/src/provision.rs:52`), camelCase:

```json
{
  "github": { "token": "...", "name": "...", "email": "..." },
  "agentEnv": "",
  "mcp": "<mcp.json text>",
  "instructions": "<Markdown for the agents>",
  "gitCredential": true,
  "personal": { },
  "planAccounts": [ ]
}
```

All fields are optional.
An empty `agentEnv` removes the env file.
`gitCredential` and `planAccounts` are left out when false or empty.
A minimal Electron app can send `{}`.
Not confirmed: whether a session can start without the GitHub part. GPUI always sends it for a cloud machine.

A relayed client may not call the MCP servers call, `host_app_reply`, `host_active_secrets` or `host_revoke_secrets` on a paired server (`relayed_refusal`, `server.rs:968`).
On a cloud machine these calls are allowed.

## 15. Minimal app checklist

### 15.1 Start

1. Find the data folder and the socket path (sections 2.2 and 2.3).
2. Read the Gateway URL and `org` from `settings.json` (section 12.4).
3. Read the Gateway token from the store (section 12.3). If none, run the device flow (section 12.1).
4. Check the store lock and the service lock (section 2.1).
   - Service runs: connect.
   - Store lock held, no service: GPUI owns the store. Show read-only, or ask the person to quit GPUI.
   - Neither: start the service (section 2.5).
5. Send the hello with `signIn` (section 4.1).
6. Call `wb_overview`.

### 15.2 Show

- The sidebar lists `projects` and `threads` from the overview. Group threads by `projectId`.
- Keep each thread up to date from `wb:thread` pushes. Replace by `id`.
- Show `status` as a dot: busy for `starting`, `running` and `approval`; a question mark for `approval`; red for `error`.

### 15.3 Open a session

1. Call `wb_thread_page {threadId, limit: 200}` and draw the events.
2. Keep the highest `seq`.
3. Apply `wb:event` and `wb:delta` pushes for this thread (sections 9.10 and 10).

### 15.4 New session

The composer defaults (`crates/nexus-desktop-new-session/src/form.rs:271-300`):

- `agent`: `claude`.
- `model`: `null`, the agent's default.
- `effort`: `null`, the model's default.
- `permissionMode`: the agent's default mode. For Claude it is `auto` (`crates/nexus-workbench/src/harness/claude.rs:264`).
- `worktree`: on. Send `worktree: {}`.

GPUI remembers the last choices per organization in `settings.json` under `newSession.<org>`.
The keys are `project`, `plain`, `agent`, `workspace` (`folder` or `worktree`) and `autoAny`, among others (`crates/nexus-desktop-services/src/paths.rs:363`, `form.rs:442-520`).
A project's own defaults win over the remembered ones.
Not confirmed: the per-agent model and effort keys under `newSession.<org>`.

The `via` default follows Gateway's route for the agent (`AgentAccess::default_via`).
Not confirmed: the exact rule. Use `subscription` when the agent's CLI is signed in, else `nexus`.

Then call `wb_thread_create` (section 8.8) and open the returned thread.

### 15.5 Talk

- Send: `wb_send` with a `messageId`.
- Stop the turn: `wb_interrupt`.
- Answer a question: `wb_approve`.
- Archive: `wb_thread_update {threadId, archived: true}`.

### 15.6 Reconnect

On a close or error, reconnect with a backoff.
GPUI starts at 200 ms and caps at 5 s (`code_run.rs`, `start_service_in`).
After the hello, do the catch-up of section 7.

## 16. Open questions

These need a decision or a check before the build.

1. Token sharing with GPUI. Electron can read GPUI's keychain item, or keep its own sign-in. Reading it needs a native keychain module and, on macOS, a keychain prompt.
2. Service ownership. Electron needs the GPUI binary to run the service. Decide whether Electron ships it, finds an installed GPUI app, or uses `nexus-host local` with fewer features.
3. In-process GPUI. When GPUI owns the store, Electron cannot run sessions. Decide whether Electron turns on `keep_agents_running` in `settings.json`, or asks the person.
4. Windows. The service does not run on Windows. Electron on Windows has no local sessions through this protocol.
5. `x-nexus-client`. Decide the value Electron sends to Gateway.
6. Shapes marked "Not confirmed" above: `PlanReport`, `Notice`, `runFacts`, `executionIdentities`, `carried`, `holds`, `liveScopes`, the account endpoints and `mcp_servers::Handed`.
