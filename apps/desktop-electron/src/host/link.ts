import WebSocket from 'ws'
import { log } from './log'

// One connection to a workbench host (the local service on its Unix socket, or a cloud machine through Gateway's
// relay). Speaks docs/HOST-PROTOCOL.md: hello, `{id, call, args}` requests, `{event, payload}` pushes. Reconnects
// with backoff; the owner catches up from `seq` after each `ready`.

export type HostInfo = { version: string; protocol: number; machine: string; org: string | null; features?: string[] }
export type LinkStatus =
  | { state: 'connecting' }
  | { state: 'ready'; host: HostInfo }
  | { state: 'offline'; error: string; retryInMs: number }
  | { state: 'refused'; error: string }

export interface LinkOptions {
  name: string
  /** Opens the socket. Called again on every reconnect. */
  open(): Promise<WebSocket>
  /** The hello body. Called on every (re)connect so a token change is picked up. */
  hello(): Promise<Record<string, unknown>>
  /** Relay links ping every 20 s and treat 70 s of silence as lost (crates/nexus-remote/src/relay.rs). */
  keepAlive?: boolean
  onStatus(status: LinkStatus): void
  onPush(event: string, payload: unknown): void
  /** Errors that need a person (a refused hello, a 401). Stops reconnecting. */
  fatal?(error: string): boolean
}

const PROTOCOL = 1
const PING_MS = 20_000
const SILENCE_MS = 70_000
const CALL_TIMEOUT_MS = 5 * 60_000

export class HostLink {
  private ws: WebSocket | null = null
  private nextId = 1
  private pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void; timer: NodeJS.Timeout }>()
  private backoff = 200
  private closed = false
  private readyWaiters: (() => void)[] = []
  status: LinkStatus = { state: 'connecting' }

  constructor(private opts: LinkOptions) {}

  start() {
    this.closed = false
    void this.connect()
  }

  close() {
    this.closed = true
    this.ws?.close()
    this.failAll('Closed.')
  }

  get ready() {
    return this.status.state === 'ready'
  }

  waitReady(timeoutMs = 30_000): Promise<void> {
    if (this.ready) return Promise.resolve()
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error(this.status.state === 'offline' || this.status.state === 'refused' ? this.status.error : 'Still connecting.')), timeoutMs)
      this.readyWaiters.push(() => {
        clearTimeout(t)
        resolve()
      })
    })
  }

  async call<T = unknown>(call: string, args: unknown = null): Promise<T> {
    await this.waitReady()
    const ws = this.ws!
    const id = this.nextId++
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id)
        reject(new Error(`${call} took too long.`))
      }, CALL_TIMEOUT_MS)
      this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject, timer })
      ws.send(JSON.stringify({ id, call, args }))
    })
  }

  private setStatus(s: LinkStatus) {
    this.status = s
    this.opts.onStatus(s)
    if (s.state === 'ready') this.readyWaiters.splice(0).forEach((fn) => fn())
  }

  private failAll(reason: string) {
    for (const [id, p] of this.pending) {
      clearTimeout(p.timer)
      p.reject(new Error(reason))
      this.pending.delete(id)
    }
  }

  private retry(error: string) {
    if (this.closed) return
    if (this.opts.fatal?.(error)) {
      this.setStatus({ state: 'refused', error })
      return
    }
    const wait = this.backoff
    this.backoff = Math.min(this.backoff * 2, 5_000)
    this.setStatus({ state: 'offline', error, retryInMs: wait })
    setTimeout(() => void this.connect(), wait)
  }

  private async connect() {
    if (this.closed) return
    this.setStatus({ state: 'connecting' })
    let ws: WebSocket
    try {
      ws = await this.opts.open()
    } catch (e) {
      return this.retry((e as Error).message)
    }
    this.ws = ws
    let helloDone = false
    let lastFrame = Date.now()
    let pinger: NodeJS.Timeout | undefined
    let refused: string | null = null

    ws.on('open', async () => {
      try {
        const body = await this.opts.hello()
        ws.send(JSON.stringify({ hello: { protocol: PROTOCOL, ...body } }))
      } catch (e) {
        ws.close()
        this.retry((e as Error).message)
      }
      if (this.opts.keepAlive) {
        pinger = setInterval(() => {
          if (Date.now() - lastFrame > SILENCE_MS) ws.terminate()
          else ws.ping()
        }, PING_MS)
      }
    })
    ws.on('pong', () => (lastFrame = Date.now()))
    ws.on('message', (data) => {
      lastFrame = Date.now()
      let msg: any
      try {
        msg = JSON.parse(data.toString())
      } catch {
        return
      }
      if (!helloDone) {
        if (msg.hello && !msg.error) {
          helloDone = true
          this.backoff = 200
          this.setStatus({ state: 'ready', host: msg.hello })
        } else if (msg.error) {
          refused = msg.error
        }
        return
      }
      if (typeof msg.id === 'number') {
        const p = this.pending.get(msg.id)
        if (!p) return
        this.pending.delete(msg.id)
        clearTimeout(p.timer)
        if ('error' in msg) p.reject(new Error(String(msg.error)))
        else p.resolve(msg.ok)
      } else if (typeof msg.event === 'string') {
        this.opts.onPush(msg.event, msg.payload)
      }
    })
    ws.on('error', (e) => log('warn', `${this.opts.name}: ${e.message}`))
    ws.on('close', (code, reason) => {
      clearInterval(pinger)
      if (this.ws === ws) this.ws = null
      this.failAll('The connection closed.')
      const why = refused ?? (reason.toString() || `closed (${code})`)
      this.retry(why)
    })
  }
}
