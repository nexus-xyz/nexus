import type { CoreConnect, CoreServerName } from '@shared/core'
import { refused } from '@shared/ipc'
import { messagePortTransport } from '@shared/nexus-kit/protocol/client'
import type { SpeechAsk, SpeechConnect, SpeechLine, SpeechNews } from '@shared/speech'
import type { Platform } from './types'

/** The page's end of each connection. */
const ends = new Set<MessagePort>()

/** A new connection, through the preload script and the host process (docs/CORE-PROTOCOL.md). */
function connect(server: CoreServerName): MessagePort {
  const { port1, port2 } = new MessageChannel()
  window.postMessage({ kind: 'nexus:core-connect', server } satisfies CoreConnect, window.location.origin, [port2])
  ends.add(port1)
  port1.addEventListener('close', () => ends.delete(port1))
  return port1
}

/** After another host process took over: a connection to the old one may have been on its way, and would wait for ever. */
function endAll() {
  for (const port of [...ends]) port.dispatchEvent(new Event('close'))
}

/** The host process holds the connection (src/host/speech.ts). */
async function speech(tell: (news: SpeechNews) => void): Promise<SpeechLine> {
  const { port1, port2 } = new MessageChannel()
  let over = false
  const end = () => {
    over = true
    ends.delete(port1)
    port1.close()
  }
  port1.onmessage = ({ data }: MessageEvent<SpeechNews>) => {
    if (over) return
    if (data.kind === 'closed') end()
    tell(data)
  }
  // The host process went away, or another one took over.
  port1.addEventListener('close', () => {
    if (over) return
    end()
    tell({ kind: 'closed', over: false, heard: false, problem: 'failed' })
  })
  ends.add(port1)
  window.postMessage({ kind: 'nexus:speech-connect' } satisfies SpeechConnect, window.location.origin, [port2])
  const ask = (what: SpeechAsk) => !over && port1.postMessage(what)
  return {
    send: (sound) => !over && port1.postMessage(sound),
    finish: () => void ask('finish'),
    close() {
      ask('close')
      end()
    },
  }
}

export function electronPlatform(): Platform {
  const bridge = window.nexus!
  let first = true
  bridge.onConnected(() => {
    if (!first) endAll()
    first = false
  })
  const os = bridge.platform === 'darwin' ? 'mac' : bridge.platform === 'win32' ? 'windows' : 'linux'
  return {
    kind: 'electron',
    os,
    has: { localEngine: true, folderPicker: true, revealInFolder: true, newWindow: true, ownTitleBar: true, glass: bridge.glass, signIn: true, withoutAccount: true, nexus: true, allowLogins: true, pointing: true, desktop: true },
    call: (method, ...args) =>
      bridge.call(method, ...args).catch((refusal) => {
        throw refused(refusal)
      }),
    on: (event, listener) => bridge.on(event, listener),
    onConnected: (listener) => bridge.onConnected(listener),
    core: (server) => messagePortTransport(() => connect(server)),
    speech,
    setZoom: (factor) => bridge.setZoom(factor),
  }
}
