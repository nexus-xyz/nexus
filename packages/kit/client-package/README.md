# @nexus-xyz/protocol

The TypeScript client of the [Nexus core protocol](https://github.com/nexus-xyz/nexus/blob/main/docs/protocol/README.md), version 2.
Use it to start agent sessions, follow them and answer them, from your own app.
It works in a browser, in Node 22 or later, in React Native and in an Electron page. It has no dependencies.

## Start a session and follow it

```ts
import { Client, webSocketTransport } from "@nexus-xyz/protocol";
import { SessionStore } from "@nexus-xyz/protocol/session-store";

const client = new Client(
  { client: { name: "my-app", version: "1.0.0" }, tokens: process.env.NEXUS_TOKEN },
  webSocketTransport("wss://api.nexus.inc/v1/core"),
);

const { rows } = await client.call("listSessions", {});
const store = new SessionStore(rows[0].id);
client.watchSession(store.session, store.after, (item) => {
  store.take(item);
  console.log(store.phase.kind, store.events.length);
});
```

The client reconnects by itself. After a drop, a session goes on from the last event the app has.
Send a change with an `idempotencyKey` (`Client.newKey()`), and the client can safely send it again.

## What is in it

| Import | What it has |
|---|---|
| `@nexus-xyz/protocol` | The client, and its WebSocket and `MessagePort` transports |
| `@nexus-xyz/protocol/types` | The type of every operation, push and error |
| `@nexus-xyz/protocol/session-store` | One session as an app holds it: events, streaming text, open prompts, turns |

## Versions

The package follows semantic versioning. Servers only add to version 2 of the protocol, so an older package keeps working.
Operations that the spec marks beta can change.
