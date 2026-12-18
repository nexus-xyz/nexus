import WebSocket from 'ws'
import { randomUUID } from 'node:crypto'
import { HostLink, type LinkStatus } from './link'
import type { Auth } from './auth'
import { GatewayError } from './gateway'
import { log } from './log'

// Cloud sessions: each runs on a cloud machine whose host Gateway relays to us (docs/HOST-PROTOCOL.md section 14).
// One relay link per machine, opened on demand and kept while a window shows one of its sessions.

export type CloudMachine = { id: string; name?: string; state: string; hostOnline?: boolean; error?: string | null; provider?: string }
export type CloudSession = {
  id: string
  state: string
  title: string | null
  error: string | null
  repo: string | null
  agent: string | null
  model: string | null
  threadId: string | null
  machine: CloudMachine | null
  createdAt?: number
}

const WAKE_POLL_MS = 2_000
const WAKE_WAIT_MS = 5 * 60_000

const machineOf = (m: any): CloudMachine | null => (m && typeof m === 'object' && m.id ? m : null)
export const sessionOf = (s: any): CloudSession => ({
  id: String(s.id),
  state: String(s.state ?? 'starting'),
  title: s.title ?? null,
  error: s.error ?? null,
  repo: s.repo ?? null,
  agent: s.agent ?? null,
  model: s.model ?? null,
  threadId: s.threadId ?? null,
  machine: machineOf(s.machine),
  createdAt: s.createdAt,
})

export class Cloud {
  private links = new Map<string, HostLink>()

  constructor(
    private auth: Auth,
    private version: string,
    private onPush: (machine: string, event: string, payload: unknown) => void,
    private onStatus: (machine: string, status: LinkStatus) => void,
  ) {}

  async sessions(): Promise<CloudSession[]> {
    try {
      const res = await this.auth.gateway.get<any>('/v1/sessions')
      const rows: any[] = Array.isArray(res) ? res : (res?.sessions ?? res?.data ?? [])
      return rows.map(sessionOf)
    } catch (e) {
      if (e instanceof GatewayError && (e.code === 'cloud_unavailable' || e.status === 404)) return []
      throw e
    }
  }

  async session(id: string): Promise<CloudSession> {
    return sessionOf(await this.auth.gateway.get(`/v1/sessions/${encodeURIComponent(id)}`))
  }

  async start(args: { prompt: string; agent?: string; model?: string | null; repo?: string | null; payer?: 'nexus' | 'plan' }): Promise<CloudSession> {
    const key = randomUUID()
    const body: Record<string, unknown> = {
      agent: args.agent ?? 'claude',
      model: args.model ?? null,
      permissionMode: 'auto',
      effort: null,
      prompt: args.prompt,
      title: args.prompt.split('\n')[0]!.slice(0, 80),
      idempotencyKey: key,
      payer: args.payer ?? 'nexus',
    }
    if (args.repo) body.repo = args.repo
    return sessionOf(await this.auth.gateway.post('/v1/sessions', body, { 'idempotency-key': key }))
  }

  /** Polls a new session until Gateway names its machine and thread. */
  async settle(id: string, onUpdate: (s: CloudSession) => void): Promise<CloudSession> {
    const deadline = Date.now() + WAKE_WAIT_MS
    for (;;) {
      const s = await this.session(id)
      onUpdate(s)
      if ((s.threadId && s.machine) || s.state === 'failed' || s.state === 'stopped' || Date.now() > deadline) return s
      await new Promise((r) => setTimeout(r, WAKE_POLL_MS))
    }
  }

  machine(id: string): Promise<CloudMachine> {
    return this.auth.gateway.get(`/v1/cloud/machines/${encodeURIComponent(id)}`)
  }

  async wake(id: string): Promise<CloudMachine> {
    let m = await this.machine(id)
    const deadline = Date.now() + WAKE_WAIT_MS
    if (m.state === 'sleeping' || m.state === 'stopping') await this.auth.gateway.post(`/v1/cloud/machines/${encodeURIComponent(id)}/wake`, {})
    while (!(m.state === 'ready' && m.hostOnline !== false)) {
      if (m.state === 'failed') throw new Error(m.error || 'The cloud machine failed to start.')
      if (Date.now() > deadline) throw new Error('The cloud machine took too long to wake.')
      await new Promise((r) => setTimeout(r, WAKE_POLL_MS))
      m = await this.machine(id)
    }
    return m
  }

  /** A session's events, read from Gateway's copy. Works while the machine sleeps. */
  async history(machine: string, thread: string): Promise<unknown[]> {
    const res = await this.auth.gateway.get<any>(`/v1/cloud/machines/${encodeURIComponent(machine)}/history/${encodeURIComponent(thread)}/events`)
    return Array.isArray(res) ? res : (res?.events ?? [])
  }

  /** The relay link to a machine's host, woken and connected. */
  async link(machine: string): Promise<HostLink> {
    const have = this.links.get(machine)
    if (have) return have
    const m = await this.wake(machine)
    const base = this.auth.gateway.base.replace(/^http/, 'ws')
    const link = new HostLink({
      name: `cloud ${machine}`,
      keepAlive: true,
      open: async () =>
        new WebSocket(`${base}/v1/cloud/machines/${encodeURIComponent(machine)}/connect`, {
          headers: { authorization: `Bearer ${this.auth.gateway.token}`, 'x-nexus-client': `desktop-electron/${this.version}` },
          handshakeTimeout: 20_000,
          perMessageDeflate: false,
        }),
      // Gateway already checked the person, so the host takes an empty token and no sign-in.
      hello: async () => ({ token: '' }),
      onStatus: (s) => {
        this.onStatus(machine, s)
        // The machine's setup comes first after each hello. A person's own server (`own`) sets itself up.
        if (s.state === 'ready' && m.provider !== 'own') link.call('host_provision', {}).catch((e) => log('warn', `host_provision: ${e.message}`))
      },
      onPush: (event, payload) => this.onPush(machine, event, payload),
      fatal: (error) => /401|403|not_machine_token/.test(error),
    })
    this.links.set(machine, link)
    link.start()
    return link
  }

  drop(machine: string) {
    this.links.get(machine)?.close()
    this.links.delete(machine)
  }

  close() {
    for (const id of [...this.links.keys()]) this.drop(id)
  }
}
