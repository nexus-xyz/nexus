import WebSocket from 'ws'
import type { Gateway } from '@shared/gateway'
import { type SpeechNews, speechAddress, speechLine } from '@shared/speech'
import { log } from './log'

// A window's way to the speech service: this process asks Gateway for the address, which has a token in it, and holds
// the connection. The window's port carries sound one way and what was heard the other way (src/shared/speech.ts).

/** What it needs of Electron's `MessagePortMain`. */
export interface SpeechPort {
  on(event: 'message', fn: (event: { data: unknown }) => void): unknown
  on(event: 'close', fn: () => void): unknown
  postMessage(news: SpeechNews): void
  start(): void
  close(): void
}

/** Gateway gives three tokens a minute. A page that asks for more connections than a person can use gets none. */
const MOST = 3
let open = 0

const socketTo = (url: string) => new WebSocket(url, { handshakeTimeout: 10_000, maxPayload: 1_000_000 }) as unknown as ReturnType<Parameters<typeof speechLine>[1]>

export function serveSpeech(port: SpeechPort, gateway: () => Pick<Gateway, 'post'>, connect = socketTo): void {
  let done = false
  const end = () => {
    if (done) return
    done = true
    open--
    line.close()
    port.close()
  }
  if (open >= MOST) {
    port.postMessage({ kind: 'closed', over: false, heard: false, problem: 'failed' })
    return port.close()
  }
  open++
  // Its first news comes after this: the address is asked for first.
  const line = speechLine(
    async () => speechAddress(await gateway().post('/v1/chat/voice-token')),
    connect,
    (news) => {
      port.postMessage(news)
      if (news.kind !== 'closed') return
      // Never the address: it has the token.
      if (news.problem) log('warn', `speech: ${news.problem}`)
      end()
    },
  )
  port.on('message', ({ data }) => {
    if (data instanceof ArrayBuffer) line.send(data)
    else if (data === 'finish') line.finish()
    else end()
  })
  // The window closed, reloaded or crashed.
  port.on('close', end)
  port.start()
}
