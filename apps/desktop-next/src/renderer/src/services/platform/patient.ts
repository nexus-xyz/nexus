import type { SocketEvents, Transport } from '@shared/nexus-kit/protocol/client'

/** The close code of a broken rule. The client never connects again after it. */
const POLICY = 1008
/** The close code of a token that ended: the client connects again, and sends again what is safe to. */
const TOKEN_ENDED = 4001
/** A server that takes the new token and then refuses it too is right, or two of us would go round for ever. */
const ONCE_IN = 60_000

const isHello = (text: string) => text.startsWith('{"hello"')
function refusesToken(text: string): boolean {
  // Most frames are words of an answer: they are not read twice.
  if (!text.includes('"invalid_token"')) return false
  try {
    const { id, error } = JSON.parse(text) as { id?: unknown; error?: { code?: unknown } }
    return id !== undefined && error?.code === 'invalid_token'
  } catch {
    return false
  }
}

interface Options {
  /** Whether the person's sign-in still counts. Asked when the server closed without a word. */
  counts(): Promise<boolean>
  now?(): number
}

/**
 * Two ends of the live connection on the website that the shared client takes for the last word, and that are not
 * always:
 *
 * - A page that is held up, by a computer that wakes or has too much to do, says its hello too late. A refusal of the
 *   hello says why first. With no word before the close it is a dropped line, or a sign-in that ended.
 * - The server took back the token while the connection was open. The website puts a new one on the next connection, and
 *   it goes on from there, once.
 */
export function patient(transport: Transport, { counts, now = Date.now }: Options): Transport {
  let renewed = -Infinity
  const mayRenew = () => {
    if (now() - renewed < ONCE_IN) return false
    renewed = now()
    return true
  }
  return {
    open(events: SocketEvents) {
      let heard = false
      let up = false
      let over = false
      const end = (code?: number) => {
        if (!over) events.closed(code)
        over = true
      }
      const socket = transport.open({
        open: () => events.open(),
        text(text) {
          if (over) return
          if (!heard) up = isHello(text)
          heard = true
          if (up && refusesToken(text) && mayRenew()) {
            socket.close()
            return end(TOKEN_ENDED)
          }
          events.text(text)
        },
        closed(code) {
          if (code !== POLICY) return end(code)
          if (heard) return end(up && mayRenew() ? TOKEN_ENDED : code)
          void counts().then((yes) => end(yes ? undefined : code))
        },
      })
      return {
        send: (text) => socket.send(text),
        close() {
          over = true
          socket.close()
        },
      }
    },
  }
}
