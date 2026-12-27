import WebSocket from 'ws'
import type { PortClosed, Transport } from '@shared/nexus-kit/protocol/client'
import { log } from './log'

// The bridge of the core protocol (docs/CORE-PROTOCOL.md). A window runs the shared client on a MessagePort. This process
// holds the real connection and the token: it adds the token to the client's hello, and moves every other frame
// unchanged. One port is one connection. The client opens a new port when it reconnects.

/** A server of the core protocol: Gateway, or the service on this computer. */
export interface CoreServer {
  name: string
  /** Asked for each connection, so a new sign-in counts from the next one. Null: the person is signed out. */
  token(): Promise<string | null> | string | null
  open(): Promise<WebSocket> | WebSocket
  /** An error frame to answer here instead of dialing, while the server is known to refuse every connection. */
  refusal?(): string | undefined
}

/**
 * Whether the windows' connections to the engine end in this state of it. Also at a sign-out, and before the engine
 * hears of it: a watch that the engine ends for that never comes back. One whose connection ended does, with the next
 * connection, once somebody is signed in.
 */
export const cutsWindows = ({ state }: { state: string }) => state === 'starting' || state === 'signed-out'

/** What the bridge needs of Electron's `MessagePortMain`. */
export interface CorePort {
  on(event: 'message', fn: (event: { data: unknown }) => void): unknown
  on(event: 'close', fn: () => void): unknown
  postMessage(message: string | PortClosed): void
  start(): void
  close(): void
}

/** Close codes of docs/protocol, "Connections". */
export const REFUSED = 1008
export const TOKEN_EXPIRED = 4001
/** Try Again Later (RFC 6455). The refusal before it says how long. */
const TRY_LATER = 1013

/** Codes that `ws` makes up when the server sent none. */
const NO_CODE = [1005, 1006]

/** Serves one connection. The answer ends it: the client reads `code` as if the server had closed. */
export function bridge(port: CorePort, server: CoreServer, ended: () => void = () => {}): (code: number | null) => void {
  let socket: WebSocket | undefined
  let over = false
  let token = ''
  let hello = false
  /** Frames from before the socket opened. */
  const waiting: string[] = []

  const end = (code: number | null, tell = true) => {
    if (over) return
    over = true
    if (tell) port.postMessage({ closed: code })
    port.close()
    if (socket?.readyState === WebSocket.CONNECTING) socket.terminate()
    else socket?.close(1000)
    ended()
  }

  const send = (frame: string) => {
    if (hello) return socket!.send(frame)
    hello = true
    const signed = withToken(frame, token)
    if (signed) socket!.send(signed)
    else end(REFUSED)
  }

  port.on('message', ({ data }) => {
    if (over) return
    if (typeof data !== 'string') return end(1000, false)
    if (socket?.readyState === WebSocket.OPEN) send(data)
    else waiting.push(data)
  })
  // The window closed, reloaded or crashed.
  port.on('close', () => end(1000, false))
  port.start()

  const connect = async () => {
    const refusal = server.refusal?.()
    if (refusal) {
      port.postMessage(refusal)
      return end(TRY_LATER)
    }
    const got = await server.token()
    if (over) return
    // Not worth a retry until the person signs in: the window then calls `reconnect()`.
    if (got === null) return end(REFUSED)
    token = got
    const opened = await server.open()
    socket = opened
    opened.on('error', (e) => log('warn', `core ${server.name}: ${e.message}`))
    if (over) return opened.terminate()
    opened.on('open', () => {
      for (const frame of waiting.splice(0)) if (!over) send(frame)
    })
    let heard = false
    opened.on('message', (data, binary) => {
      heard = true
      if (!over && !binary) port.postMessage(data.toString())
    })
    // A refusal of the hello says why first. Without a word it is a hello that came too late, from a window that was held
    // up while the computer woke: the client never connects again after 1008, and has to here.
    opened.on('close', (code) => end(NO_CODE.includes(code) || (code === REFUSED && !heard) ? null : code))
  }
  connect().catch((e: Error) => {
    log('warn', `core ${server.name}: ${e.message}`)
    end(null)
  })
  return end
}

/** `transport`, but answered here with `server`'s refusal while it has one, so nothing dials. */
export function heldTransport(server: CoreServer, transport: Transport): Transport {
  return {
    open(events) {
      const refusal = server.refusal?.()
      if (!refusal) return transport.open(events)
      let over = false
      queueMicrotask(() => {
        if (over) return
        events.text(refusal)
        events.closed(TRY_LATER)
      })
      return { send: () => {}, close: () => void (over = true) }
    },
  }
}

/** The client's hello with the token in it. Undefined: `frame` is not a hello. */
function withToken(frame: string, token: string): string | undefined {
  try {
    const { hello } = JSON.parse(frame) as { hello?: unknown }
    if (typeof hello === 'object' && hello !== null) return JSON.stringify({ hello: { ...hello, token } })
  } catch {
    // Not JSON.
  }
  return undefined
}
