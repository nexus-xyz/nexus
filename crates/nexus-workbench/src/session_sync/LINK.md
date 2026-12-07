# Device link v1: phone ↔ computer remote control without Gateway in the data path

This is the contract for phone remote control over one end-to-end encrypted link.
Read it before you change the computer's link (`crates/nexus-link`, `crates/nexus-workbench/src/device_link/`) or the
phone's (`packages/kit/src/link/`).
The section "This repository" at the end says where each part lives here.

## Goal

Gateway does sign-in, device trust (register, approve, revoke, directory of public keys), pairing, and the encrypted
session history. Everything live — commands, results, computer requests, live events, control state, heartbeats —
goes over one end-to-end encrypted link between the phone and the computer. Gateway may carry that link's bytes as a
blind relay when the devices can't reach each other, but it never reads, stores or writes a database row per message.

Before the link, an idle desktop with Remote control on made ≈ 270–310 Gateway requests/min (2 s command poll, 2 s
request-inbox poll, 15 s presence PUT, 15 s lease PUT per thread, uncached `GET /v1/devices` and `GET /v1/orgs/settings`
on every pass); each CLI run added ≈ 95/min; the phone ≈ 14/min idle and up to ≈ 76/min while the computer slept. The
end state of this contract removes all of those loops.

## 1. Roles

- **Computer**: one *link host* per computer id per machine. The desktop app's background service (or `nexus-host`)
  is the link host when it runs; otherwise `nexus devices serve`; otherwise the first `nexus claude` / `nexus codex`
  run takes the role (leader by an exclusive lock file in the Nexus state dir). Other runs on the machine attach to
  the link host over a local socket (same private-socket rules as the existing app socket) and receive the commands
  for their threads from it. Exactly one process holds the Gateway host connection.
- **Phone**: the controller. PC-controls-PC is out of scope for v1.

## 2. Gateway: blind switchboard

Gateway generalizes its cloud-machine relay so it also joins computers.
Same semantics: frame-blind, never reads/logs/stores a frame, ping every 20 s, a leg quiet 45 s is dead, 10 s for the
host to open a stream, at most 8 streams per computer, 16 MiB max frame, 4 MiB buffer per direction, close 1008 when
access ends, 1012 on shutdown, 1013 when the host doesn't open in time.

Routes (all WebSocket except the last):

- `GET /v1/computers/{computerId}/link/host` — the computer's control connection. A new one replaces the old one
  (close 1000 `replaced`). Gateway sends text frames `{"type":"open","stream":"<id>","device":"<phoneDeviceId>"}`.
- `GET /v1/computers/{computerId}/link/host/streams/{stream}` — the computer's leg of one stream.
- `GET /v1/computers/{computerId}/link/connect` — the phone's leg. 409 `computer_offline` when no host connection,
  429 `too_many_streams`.
- `GET /v1/computers/connected` — JSON `{"computers":[{"computerId":"…","since":"<RFC3339>"}]}`: the caller's
  computers that have a live host connection (any Gateway copy). Plain read, no DB write.

Authentication on every WebSocket route, checked before the upgrade and again at each ping:

- `Authorization: Bearer <token>` — the caller (person + tenant), as today.
- `x-nexus-device-id: <deviceId>` and `x-nexus-link-proof: <base64 Ed25519 signature>` over the UTF-8 bytes of
  `"nexus-link-gateway-v1\n" + role + "\n" + gatewayOrigin + "\n" + computerId + "\n" + deviceId + "\n" + issuedAt`
  where `role` is `host` or `connect`, `gatewayOrigin` is the origin of the Gateway base URL the client used (section
  4; e.g. `https://gw.example`),
  and `issuedAt` (RFC 3339, also sent as `x-nexus-link-issued-at`) is within ±60 s of Gateway's clock (clients use the
  existing `serverTime` offset). The device must be the caller's, trusted, not revoked, with that signing key.
- `host` routes: the computer row (from `GET /v1/computers` data, read only) must belong to the caller and its
  `runnerDeviceId` must equal the header device.
- `connect`: the computer must belong to the caller (same person, same tenant).
- Revocation or sign-out closes the leg with 1008 at the next ping.

Gateway keeps which of its copies holds each computer's host connection, refreshed every minute, and forwards a leg
that lands on another copy. That record is Gateway-internal and is not written per message.

## 3. Direct path (no Gateway in the data path)

- While Remote control is on (and the content policy allows it), the link host listens on `ws://<addr>:<port>/v1/link`
  on every non-loopback private interface: RFC 1918 IPv4, 100.64.0.0/10 (Tailscale/CGNAT), IPv6 ULA and link-local.
  With Remote control off no port is open. Port: random once, persisted in the computer's store.
- The direct path carries traffic without Gateway, but identity needs the directory: a new handshake verifies the
  phone, and a linked phone is checked again every 60 s. While Gateway cannot be reached, the computer uses the last
  directory it verified for up to 10 min; after that it fails closed (drops the link, refuses new handshakes).
- Same handshake and messages as the relay path (sections 4–5). An unauthenticated peer gets the handshake failure
  and nothing else; the listener caps half-open connections (16) and handshakes per remote address (10/min).
- Its URLs go to the phone inside the encrypted `hello` (`direct`). The phone remembers the last direct URL that
  worked per computer and tries it first next time, in parallel with the relay; the first link to finish the
  handshake wins and the other is closed. While on the relay, the phone tries `direct` URLs (2 s timeout each); on
  success it moves to the direct link and closes the relay stream. When a direct link drops, it reconnects via relay.
- iOS: `NSLocalNetworkUsageDescription` and `NSAppTransportSecurity.NSAllowsLocalNetworking = true`.

## 4. Handshake: Noise_NN_25519_ChaChaPoly_SHA256, then Ed25519 identity

Each WebSocket binary frame is exactly one Noise message (≤ 65 535 bytes). Text frames are never used on the link.

- Prologue (bytes): `"nexus-link-v1\n" + gatewayOrigin + "\n" + tenantId + "\n" + personId + "\n" + computerId`.
  Both sides must use the same Gateway origin string: the browser's origin of the Gateway base URL (lowercase scheme
  and host, no userinfo, no path, no default port: `https://GW.example:443/api` → `https://gw.example`;
  `http://127.0.0.1:8080` stays). Shared cases: `packages/kit/src/link/origin-v1.fixture.json`.
- Message 1, phone → computer: `-> e`, empty payload.
- Message 2, computer → phone: `<- e, ee`, empty payload.
- Then both sides take the handshake hash `h` (32 bytes, the final Noise `h`).
- First transport message each way is `auth` (JSON, section 5 framing). The phone sends its own right after message
  2; the computer reads and verifies it before it sends its own, so a peer that does not verify learns nothing:
  - phone: `{"type":"auth","device":"<phoneDeviceId>","sig":"<b64>"}`
  - computer: `{"type":"auth","device":"<runnerDeviceId>","computer":"<computerId>","sig":"<b64>"}`
  - `sig` = Ed25519 over `"nexus-link-auth-v1\n" + role + "\n"` (UTF-8) followed by the 32 raw bytes of `h`,
    `role` = `phone` or `computer`. Base64 is standard with padding.
- Verification:
  - Computer: the phone device must be a verified holder in its trust directory (same rules the code-command path
    uses today, including the per-phone grant under approvals trust: `control_allows_in`). Unknown device → refresh
    the directory once, then refuse. Those refreshes are limited per source (a remote address, a relay stream's
    device), so one peer cannot spend another's.
  - Phone: the device must be the computer's runner device from the computer's signed record (verified as today)
    and trusted; `computer` must equal the computer id it dialed.
  - Nothing but `auth` is accepted before both verify; deadline 10 s from the WebSocket open. Failure: close 1008.
    The computer sends a peer that did not verify nothing on the link; the phone may send
    `{"type":"error","code":"auth_failed"}` before it closes.
- Transport keys: Noise split. Nonces are the implicit counters. Close and re-handshake after 2^32 messages or 24 h.
- Test vectors: both implementations pass the cacophony test vector for `Noise_NN_25519_ChaChaPoly_SHA256`
  (fixed ephemerals, prologue, payloads) and the shared fixture `packages/kit/src/link/handshake-v1.fixture.json`
  (the computer side generates it with fixed keys; the phone side replays it).

Why NN + signatures and not IK: the trust root is the Ed25519 signing key (the approval chain signs it), and this
avoids reusing the X25519 HPKE key in a second protocol.

## 5. Messages

Plaintext of each transport message = 1 flag byte (`0x00` last chunk, `0x01` more follows) + a chunk of a UTF-8
JSON document. Reassemble chunks into one JSON object; max 16 MiB per object. Unknown `type` → ignore (forward
compatibility); unknown fields → ignore.

- `hello` (computer → phone, right after auth):
  `{"type":"hello","name","generation","capabilities":[…],"direct":["ws://…/v1/link"],"serverTime":"<RFC3339>"}`
- `ping` / `pong` `{"type":"ping","t":<ms>}` → `{"type":"pong","t":<same>}`. Either side pings after 15 s without
  receiving anything; 45 s of silence = dead → close and reconnect (phone) / drop the peer (computer). These are the
  only heartbeats. They never reach Gateway's database.
- Computer requests (projects, branches, start, settings, changes, compact, handoff, describe…):
  `{"type":"request","id":"<uuid>","request":<the same JSON the phone seals today for /v1/computers/{id}/requests>}`
  → `{"type":"reply","id","reply":<the same JSON the computer seals today as the reply>}`.
  Same handling code, same policy checks; the link replaces seal+sign+mailbox. Every `reply.reply` carries
  `requestId` and `computerId` copied from the request whenever the request's `id` is readable, refusals included.
- Code commands (send, stop, approve):
  `{"type":"command","id":"<uuid>","threadId","action":<the same action JSON as today's sealed command>}`
  → `{"type":"command.state","id","state":"claimed"|"completed"|"rejected","reason"?}`.
  Same allowlist, same "never run twice" reservation by id, same content policy and per-phone grant checks.
- Live session:
  `{"type":"watch","threadId","after":<seq>}` → computer sends backlog after `after` then live events as
  `{"type":"events","threadId","events":[<plaintext event objects with seq>]}` (≤ 100 per message);
  `{"type":"thread","threadId","title","status","lastSeq",…}` when the summary changes;
  `{"type":"unwatch","threadId"}`.
- Control state (replaces leases): `{"type":"control","threadId","enabled":bool,"reason"?}` sent on `watch` and
  whenever it changes (run ended, control turned off, policy refused).
- `{"type":"error","id"?,"threadId"?,"code","message"}`. Every error about a watch carries its `threadId`
  (`unknown_thread`, `content_stays`, `watch_ended` for a watch that has to end): the phone drops that watch and
  follows the thread from Gateway's stream.
- Nothing the computer sends is dropped: each message waits for room in the link's bounded outbox, and a watch that has
  to end sends its `error` first.

The computer records, locally, which phone device is linked and when (for "Controlled from …" and the phones' "last
seen" on the Devices page). The phone no longer sends its own presence heartbeat to Gateway.

## 6. What stays on Gateway

- Sign-in, `POST /v1/devices`, approve/revoke, `GET /v1/devices` (cached by clients; refreshed on an unknown device,
  on a trust change, or every 10 min — never per pass), pairing requests, key copies.
- `PUT /v1/computers/{id}/presence`: the computer publishes its signed record (name, capabilities, enabled) on start
  and when one of those changes — not as a heartbeat. The record's `expiresAt` no longer means offline; the phone
  verifies the signature for identity and uses `GET /v1/computers/connected` and the link itself for online.
- Encrypted session history: the existing upload of sealed events and key copies stays (batched), so the phone can
  read past sessions while the computer is off.
- Messages for a sleeping computer: only when no link can be opened, the phone uses the existing
  `POST /v1/threads/{t}/commands` with `waits`. The computer drains `GET /v1/devices/{me}/code-commands` once at start,
  once on wake from sleep, and once each time its host connection (re)connects — never on a timer.

## 7. Removed in the end state

- Computer: 2 s command poll, 2 s request-inbox poll, 15 s presence PUT, 15 s per-thread lease PUT,
  `/v1/computers/stream` SSE, per-pass `GET /v1/devices` and `GET /v1/orgs/settings` (cache them; refresh on change
  or every 10 min).
- Phone: 25 s presence PUT, 15 s `/v1/computers` + `/v1/devices` re-reads, 2 s control poll, command and request
  receipt polls, the thread SSE while a link is live (history after a gap is read once from Gateway).

## 8. Compatibility

Phones already installed speak only the mailbox. Computers keep the existing mailbox loops for one release, behind
one switch (`legacy_mailbox`, default on), so they can be deleted in one follow-up once the new phone build ships. The
new phone uses the link whenever `GET /v1/computers/connected` lists the computer or a remembered direct URL answers,
and falls back to the mailbox only for computers that don't speak the link.

## 9. Not in v1

WebRTC/ICE/STUN/TURN hole punching, PC-controls-PC, push notifications.

## This repository

`crates/nexus-link` is the wire: the Noise handshake (`noise.rs`), the signed texts (`auth.rs`), the framing
(`frame.rs`), the messages (`message.rs`), one link over a WebSocket (`channel.rs`), the Gateway host connection
(`gateway.rs`), the direct listener (`direct.rs`) and the host lock and run socket (`local.rs`).
`tests/vectors.rs` checks the cacophony vector, and `tests/fixture.rs` writes and checks the shared fixture.

`crates/nexus-workbench/src/device_link/` is the computer's side.
The host answers a thread only when its `Computer` owns it: the desktop app and `nexus devices serve` own every session
in their store, a `nexus claude` / `nexus codex` run hosting the link only its own (the CLI's session log holds every
run's). Any other thread goes to the attached run that owns it. An attached run's answers go through the host one at a
time: the host reads the next only once the last is on the phone's link, so a run's watch waits instead of dropping.
When `nexus devices serve` finds a run hosting, it asks it to hand over (`{"type":"yield"}` on the socket); the run
stops hosting and attaches to the new host.
`Api::run_device_link_until_shutdown` hosts the link for the desktop app, its service, `nexus-host` and
`nexus devices serve`; `run_computer_control_until_shutdown` starts it.
The lock and the socket live in `link/` beside the computer's store.
A `nexus claude` or `nexus codex` run calls `Workbench::run_thread_link`: it attaches to the host of the CLI's computer
(`nexus devices serve`'s store), or hosts the link itself when none runs.
A `request` runs through the mailbox's request code (`computer/link_request.rs`), a `command` through
`Workbench::control_direct`, and a `watch` reads the local store (`device_link/watch.rs`).

Each event in `events` is the plaintext the upload seals (`version`, `at`, `thread`, `event_json`), with `seq`, the
zero-based number the history uses. A `watch` whose `after` is past the last event sends no backlog, only live events.
`thread` carries `title`, `status`, `lastSeq`, `model`, `agent` and `updatedAt`.
`control` reasons are `control_off`, `not_allowed`, `policy`, `not_ready`, `ended` and `unavailable`.
`command.state` reasons are `invalid_action`, `unknown_thread`, `duplicate`, `uncertain`, `unavailable` and `refused`.

The device link and its host read a cached directory (`session_sync/gateway/cache.rs`).
It stands 10 minutes, and a device it does not know reads it again.
While a phone is linked, the directory is read again at least once a minute, and each linked phone is checked again
against it, so a phone revoked elsewhere is dropped within a minute.
The mailbox never uses that cache: each read of commands or requests, each key preparation and each presence verifies
a directory read from Gateway, so a revocation takes effect at the next read.
The organization's settings, which carry the content policy, stand one minute.

`legacy_mailbox` is `Config::legacy_mailbox`; `NEXUS_LEGACY_MAILBOX=0` turns the mailbox loops off.
