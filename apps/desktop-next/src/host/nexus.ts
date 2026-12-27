import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { agentBase, agentEnv } from '@shared/agentApi'
import { agentCall } from '@shared/nexus-agent/call'
import { type Keep, NexusServer } from '@shared/nexus-agent/server'
import type { Served } from '@shared/served'
import type { Auth } from './auth'
import { type CorePort, REFUSED } from './core'
import { configDir } from './paths'

// The person's own agent, Nexus, as a server of the core protocol beside Gateway and the engine. The translator is
// src/shared/nexus-agent, which knows nothing of this process: here it gets the person's token, and what it keeps.

const file = () => join(configDir(), 'nexus-conversation.json')
/** People of this computer whose conversation is remembered. */
const MOST = 10

function readAll(): Record<string, string> {
  try {
    const all = JSON.parse(readFileSync(file(), 'utf8')) as Record<string, unknown>
    return Object.fromEntries(Object.entries(all).filter((one): one is [string, string] => typeof one[1] === 'string' && /^[A-Za-z0-9._-]{1,64}$/.test(one[1])))
  } catch {
    return {}
  }
}

/** The id of one person's conversation in one organization, and none of its words. */
export function keepFor(scope: string): Keep {
  const name = createHash('sha256').update(scope).digest('hex').slice(0, 32)
  return {
    read: () => readAll()[name],
    write(conversation) {
      const { [name]: was, ...others } = readAll()
      if (was === conversation) return
      const next = Object.entries({ ...others, ...(conversation && { [name]: conversation }) }).slice(-MOST)
      try {
        mkdirSync(configDir(), { recursive: true, mode: 0o700 })
        writeFileSync(file(), JSON.stringify(Object.fromEntries(next)), { mode: 0o600 })
      } catch {
        // The next start begins a new conversation then.
      }
    },
  }
}

export class NexusAgent {
  #server: NexusServer | undefined
  #scope: string | null = null

  constructor(
    private readonly auth: Auth,
    private readonly client: string,
  ) {}

  /** Somebody else is signed in, or nobody. Nothing of the one before goes on. */
  turnTo(scope: string | null) {
    if (scope === this.#scope) return
    this.#scope = scope
    this.#server?.end()
    this.#server = undefined
  }

  /** Undefined: nobody is signed in, or their Nexus has no agent service. */
  server(): NexusServer | undefined {
    const base = () => agentBase(this.auth.gateway.base, agentEnv())
    if (!this.#scope || !base()) return undefined
    return (this.#server ??= new NexusServer({
      call: agentCall(() => {
        const at = base()
        const { token } = this.auth.gateway
        return at && token ? { base: at, token, client: this.client } : undefined
      }),
      keep: keepFor(this.#scope),
      version: this.client,
      texts: process.platform === 'darwin',
    }))
  }
}

/** Serves one connection of a window from this process, as `bridge` does for the servers that are elsewhere. */
export function serveHere(port: CorePort, server: () => Promise<Served | undefined>, ended: () => void = () => {}): (code: number | null) => void {
  const waiting: string[] = []
  let link: ReturnType<Served['connect']> | undefined
  let over = false
  const end = (code: number | null, tell = true) => {
    if (over) return
    over = true
    link?.end()
    if (tell) port.postMessage({ closed: code })
    port.close()
    ended()
  }
  port.on('message', ({ data }) => {
    if (over) return
    if (typeof data !== 'string') return end(1000, false)
    if (link) link.receive(data)
    else waiting.push(data)
  })
  port.on('close', () => end(1000, false))
  port.start()
  void server().then((found) => {
    if (over) return
    if (!found) return end(REFUSED)
    link = found.connect((frame) => !over && port.postMessage(frame), end)
    for (const frame of waiting.splice(0)) link.receive(frame)
  })
  return end
}
