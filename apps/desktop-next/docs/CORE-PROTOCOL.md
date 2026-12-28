# The core protocol in Electron

The core protocol is version 2 of how a Nexus app talks to Gateway and to the service on this computer.
Its spec is [docs/protocol/README.md](../../../docs/protocol/README.md).
This app is the reference for a client that runs in a sandboxed page: the page has the whole client, and never a token or a socket.

```text
page: core('cloud')              preload             host process                     server
  shared client ── MessagePort ─► passes the port ─► bridge ── WebSocket + token ──► Gateway
                                                       └────── WebSocket + token ──► service on this computer
```

## Use it

```ts
import { core } from '@/services/core'

const page = await core('local').call('listSessions', {}) // or 'cloud'
const watch = core('local').watchSession(id, store.after, (item) => store.take(item)) // SessionStore, in nexus-kit
```

Only models do this. `models/sessions` already watches the lists, and the sessions that are open.
In a browser the same client runs over a plain WebSocket (`services/platform/browser.ts`).

## Rules of the bridge (`src/host/core.ts`)

- One port is one connection. The client opens a new port when it reconnects.
- Each message on the port is one frame, as text.
- The bridge adds the token to the hello and moves every other frame unchanged. A token that the page sent is replaced.
- A first frame that is not a hello ends the connection. It never reaches the server.
- The side that ends sends `{ closed: code | null }`, with the server's close code. The client does what the code asks for.
- The client owns reconnects, pings and catch-up. The bridge has no timers and no state between connections.
- Signed out: the bridge answers 1008 and the client stops. `models/account.ts` starts it again after a sign-in.
- Another person or organization: the bridge ends Gateway's connections with 4001. The clients come back at once, with the new token.
- A window that closes, reloads or crashes closes its ports, and the bridge closes their sockets.

The context bridge of Electron cannot carry a port.
So the page posts one end to its own window, and the preload script passes it on to the host process.

## The shared client

`src/shared/nexus-kit` is a copy of the client in `packages/kit`. Its README names the commit.
`npm run core:sync` takes a new copy from this checkout, or from the one in `NEXUS_REPO`.
The copy and the engine move to a newer commit together, so that is a step of its own.

## Check it

- `npm test` runs the client, the bridge and a real WebSocket server in one process. It checks that the page never hears the token.
- `npm run smoke` runs the built app against the fake server.
- `npm run core:check` runs the built app against a real `nexus-host`, with a fake agent.

## Not done

- The bridge does not hold back a server when a page is slow to read. A `MessagePort` has no limit to wait on.
