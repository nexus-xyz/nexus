import type { ClientRequest, IncomingMessage } from 'node:http'
import WebSocket from 'ws'
import type { CloudOff } from '@shared/contract'
import { CloudReads } from '@shared/cloud-read/server'
import type { Auth } from './auth'
import type { CoreServer } from './core'

// Gateway as a server of the core protocol, and what stands in for it while Gateway does not offer the protocol: the
// same sessions over REST, only to read (src/shared/cloud-read).

/** How long the app leaves a Gateway alone after it said that its core protocol is off. Each try costs it a 503. */
export const HOLD_MS = 3_600_000
const OFF = 'core_socket_off'

/** The token goes in the hello, never in a header. `off` hears whether Gateway has the core protocol switched off
 *  (`NEXUS_CORE_SOCKET`), for everybody or for this organization. */
export const cloudCore = (auth: Auth, client: string, restored: Promise<void>, off: (off: CloudOff) => void = () => {}): CoreServer => ({
  name: 'cloud',
  token: () => restored.then(() => auth.gateway.token),
  open: () => {
    const socket = new WebSocket(`${auth.gateway.base.replace(/^http/, 'ws')}/v1/core`, {
      headers: { 'x-nexus-client': client },
      handshakeTimeout: 20_000,
      perMessageDeflate: false,
    })
    // Only the answer to the hello says whether this organization is served.
    socket.once('message', (data) => {
      const said = data.toString().slice(0, 4_000)
      if (said.startsWith('{"hello"')) off(false)
      else if (said.includes(`"${OFF}"`)) off('org')
    })
    // With a listener, ending the socket is ours to do.
    socket.on('unexpected-response', (_request: ClientRequest, response: IncomingMessage) => {
      let said = ''
      response.on('data', (chunk: Buffer) => said.length < 4_000 && (said += chunk.toString()))
      response.on('end', () => {
        if (response.statusCode === 503 && said.includes(`"${OFF}"`)) off('server')
        socket.terminate()
      })
      response.on('error', () => socket.terminate())
    })
    return socket
  },
})

export class Cloud {
  off: CloudOff = false
  readonly core: CoreServer
  #scope: string | null = null
  #reads: CloudReads | undefined
  #again: ReturnType<typeof setTimeout> | undefined
  /** The Gateway that said "off", and until when nothing dials it again. */
  #held: { base: string; until: number } | undefined
  /** The first dial of a Gateway that has not let anybody in yet. The others wait for what it says. */
  #first: Promise<void> | undefined
  #lets: string | undefined

  /** `look`: connect to Gateway once more. A refusal of the organization ends a connection for good. After one of the
   *  whole Gateway the news watch waits, and asks once when the hold is over. */
  constructor(
    private readonly auth: Auth,
    private readonly client: string,
    private readonly restored: Promise<void>,
    private readonly tell: { changed(off: CloudOff): void; look(): void },
    private readonly now = Date.now,
  ) {
    const plain = cloudCore(auth, client, restored, (off) => this.#heard(off))
    this.core = { ...plain, refusal: this.#refusal, open: () => this.#dial(plain) }
  }

  #refusal = () => {
    const left = this.#held?.base === this.auth.gateway.base ? this.#held.until - this.now() : 0
    if (left <= 0) return undefined
    // A server_error with its wait: the client tries again after it, and does not stop for good.
    return JSON.stringify({ error: { type: 'server_error', code: OFF, message: 'Gateway has the core protocol switched off.', nexus: { retryAfterMs: left } } })
  }

  /** All windows and the news watch connect in the same moment, and one of them is enough to hear "off". */
  async #dial(plain: CoreServer): Promise<WebSocket> {
    const { base } = this.auth.gateway
    if (this.#lets !== base && this.#first) {
      await this.#first
      if (this.#refusal()) throw new Error('Gateway has the core protocol switched off.')
    }
    if (this.#lets === base) return plain.open()
    // Before anything is waited for: the next one asks in the same moment.
    let answered!: () => void
    const first = (this.#first = new Promise<void>((done) => (answered = done)))
    void first.then(() => this.#first === first && (this.#first = undefined))
    try {
      const socket = await plain.open()
      socket.once('open', () => ((this.#lets = base), answered())).once('close', answered)
      return socket
    } catch (error) {
      answered()
      throw error
    }
  }

  #heard(off: CloudOff) {
    clearTimeout(this.#again)
    if (off === 'org') this.#again = setTimeout(this.tell.look, HOLD_MS)
    this.#held = off === 'server' ? { base: this.auth.gateway.base, until: this.now() + HOLD_MS } : undefined
    if (off === 'server') this.#lets = undefined
    if (off === this.off) return
    this.off = off
    if (!off) this.#drop()
    this.tell.changed(off)
  }
  #drop() {
    this.#reads?.end()
    this.#reads = undefined
  }

  /** Somebody else is signed in, or another organization is open. */
  turnTo(scope: string | null) {
    if (scope === this.#scope) return
    this.#scope = scope
    this.#drop()
    if (this.off === 'org') this.#heard(false)
  }

  /** Somebody looks at a window, or it was hidden. */
  looked = (looks = true) => this.#reads?.looked(looks)

  /** Undefined: nobody is signed in. */
  reads = async (): Promise<CloudReads | undefined> => {
    await this.restored
    const { account } = this.auth
    if (!this.#scope || !account) return undefined
    const org = account.org ? { id: account.org, name: account.orgName ?? account.orgSlug ?? account.org, ...(account.orgSlug && { handle: account.orgSlug }) } : undefined
    return (this.#reads ??= new CloudReads(() => this.auth.gateway, org, this.client))
  }
}
