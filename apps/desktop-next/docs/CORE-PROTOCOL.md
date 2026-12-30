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

## Window commands

An agent's app actions that change the window (`do_app_action`: `window.read`, `session.open`, `settings.open`,
`side_pane.toggle`, `setting.get`, `setting.set`…) reach the page as a `uiRequest` with `feature: 'window'`.

- Only the client of the service on this computer offers `window` (`services/core.ts`, `HERE`). App actions run only on
  that engine, and the cloud sends none. The host process's own client offers `browser` alone.
- `features/agent-window` answers each command with the result that a window of the GPUI app gives, with the fields
  that the engine's undo reads (`changed`, `was`, `open`). A refusal is an `error` whose words start with its code,
  such as `bad_input: …`.
- A setting changes only when it is on the engine's allowlist and this app keeps it. Any other one, and each command
  that this app does not do yet (`theme_layout`, `fold_projects`, the project ones, a command it does not know), is
  refused at once with `unsupported: …`, by name. The engine never waits for this page.
- `propose_interface` answers at once (`features/agent-window/preview.ts`). The page checks the change with the kit's theme
  rules for a catalog manifest (`shared/nexus-kit/theme-rules`, as `palette.ts` does), then checks again what the
  window would wear: the person's colours, what they kept, and the change over them. It shows the change as a preview,
  with the agent's reason and **Keep** and **Discard**. Left alone, the preview goes back after 30 seconds. A new
  proposal takes the place of one that waits. A proposal that is not shown answers `{shown: false, refusals}` with no
  `change_id`, so it has no undo. Each refusal is `{code, at, message}`: a code of the theme rules, or one of the
  page's own:
  - `unsupported` at `layout`: the preview shows colours only.
  - `default_interface`: the window wears the default interface (Restore default interface, `models/surface.ts`). It
    shows no proposal, and paints no kept colours.
- The preview is the asking window's alone. The person's choice stays in the page and never reaches the engine. A kept
  change shows in every open window of the person (`features/agent-window/keptColours.ts`: the windows tell each other
  over a BroadcastChannel, and a window that opens asks the others) until the agent's undo, until the person chooses
  other colours themselves, until Restore default interface (it clears them in every window and drops a preview), or
  until the app quits. Nothing is written to the disk: a new start of the app wears none.
- `read_interface` answers `{worn, pending}`: the person's colours with what they kept over them (catalog token names),
  or `null` (also in a window of the default interface), and whether a preview waits. `undo_interface` takes back a preview that waits, or the last change kept,
  and answers `{change_id, changed}`.
- A request that comes again after a reconnect, with the same `id`, is done once.

## Check it

- `npm test` runs the client, the bridge and a real WebSocket server in one process. It checks that the page never hears the token.
- `npm run smoke` runs the built app against the fake server.
- `npm run core:check` runs the built app against a real `nexus-host`, with a fake agent.

## Not done

- The bridge does not hold back a server when a page is slow to read. A `MessagePort` has no limit to wait on.
