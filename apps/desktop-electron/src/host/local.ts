import WebSocket from 'ws'
import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, openSync, readFileSync, statSync, truncateSync, writeSync } from 'node:fs'
import { dirname } from 'node:path'
import { HostLink, type LinkStatus } from './link'
import { installedGpuiBinary, servicePaths } from './paths'
import { log } from './log'
import type { Auth } from './auth'

// The local background service: the same process and session store the GPUI app uses when "Keep agents running"
// is on (docs/HOST-PROTOCOL.md section 2). Electron finds it, starts it when it is not running, and connects.

export type LocalState =
  | { state: 'unsupported'; reason: string }
  | { state: 'signed-out' }
  | { state: 'no-service'; reason: string }
  | { state: 'starting' }
  | { state: 'held-by-gpui' }
  | { state: 'link'; link: LinkStatus }

const POLL_MS = 50
const START_WAIT_MS = 20_000
const IDLE_EXIT_SECS = 900
const LOG_CAP = 1 << 20

/** Dev only: run sessions without a Nexus sign-in (the host's `NEXUS_BYO_PROVIDERS` opt-in). */
export const localOnly = () => process.env.NEXUS_ELECTRON_LOCAL_ONLY === '1'

function pidAlive(pid: number) {
  try {
    process.kill(pid, 0)
    return true
  } catch (e) {
    return (e as NodeJS.ErrnoException).code === 'EPERM'
  }
}

function lockPid(path: string): number | null {
  try {
    const pid = Number(readFileSync(path, 'utf8').trim())
    return Number.isInteger(pid) && pid > 0 ? pid : null
  } catch {
    return null
  }
}

/** The service runs when its lock names a live process and its socket and token exist. */
function serviceRunning(p = servicePaths()) {
  const pid = lockPid(p.hostLock)
  return pid !== null && pidAlive(pid) && existsSync(p.socket) && readToken(p) !== null
}

function readToken(p = servicePaths()): string | null {
  try {
    const t = readFileSync(p.token, 'utf8').trim()
    return t.length >= 32 ? t : null
  } catch {
    return null
  }
}

/** GPUI runs sessions in its own process. The store lock holds no pid, so read why the service refused to start. */
function heldByGpui(p = servicePaths()) {
  try {
    const tail = readFileSync(p.log, 'utf8').slice(-4000)
    return /owns these Code sessions/.test(tail.split('starting the service from Nexus').pop() ?? tail)
  } catch {
    return false
  }
}

export class LocalService {
  link: HostLink | null = null
  state: LocalState = { state: 'starting' }
  private listeners = new Set<(s: LocalState) => void>()

  constructor(
    private auth: Auth,
    private bundledHost: string | null,
    private onPush: (event: string, payload: unknown) => void,
  ) {}

  onState(fn: (s: LocalState) => void) {
    this.listeners.add(fn)
  }
  private set(s: LocalState) {
    this.state = s
    this.listeners.forEach((fn) => fn(s))
  }

  /** The program and arguments that run the service. The installed GPUI binary has every desktop feature. */
  private command(): { program: string; args: string[] } | null {
    const p = servicePaths()
    const common = ['--data', p.data, '--socket', p.socket, '--idle-exit', String(IDLE_EXIT_SECS)]
    const gpui = installedGpuiBinary()
    if (gpui) return { program: gpui, args: ['service', ...common] }
    if (this.bundledHost) return { program: this.bundledHost, args: ['local', ...common] }
    return null
  }

  private async ensureRunning(): Promise<void> {
    const p = servicePaths()
    if (serviceRunning(p)) return
    const cmd = this.command()
    if (!cmd) throw new Error('Install Nexus for desktop, or build nexus-host (npm run host:build).')
    mkdirSync(dirname(p.socket), { recursive: true, mode: 0o700 })
    mkdirSync(dirname(p.hostLock), { recursive: true, mode: 0o700 })
    try {
      if (statSync(p.log).size > LOG_CAP) truncateSync(p.log, 0)
    } catch {}
    const err = openSync(p.log, 'a', 0o600)
    writeSync(err, `\n-- starting the service from Nexus (Electron) at ${new Date().toISOString()}\n`)
    log('info', `starting the service: ${cmd.program} ${cmd.args.join(' ')}`)
    const child = spawn(cmd.program, cmd.args, { detached: true, stdio: ['ignore', 'ignore', err], env: process.env })
    child.unref()
    const deadline = Date.now() + START_WAIT_MS
    while (Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, POLL_MS))
      if (serviceRunning(p)) return
      if (child.exitCode !== null) break
    }
    if (heldByGpui(p)) throw Object.assign(new Error('held'), { held: true })
    throw new Error(`The background service did not start. See ${p.log}.`)
  }

  private hello(): Record<string, unknown> {
    const token = readToken()
    if (!token) throw new Error('The service has no token yet.')
    const scope = this.auth.scope()
    const gw = this.auth.gateway
    if (scope && gw.token) return { token, clientFeatures: [], signIn: { gateway: gw.base, token: gw.token, scope, accounts: [] } }
    if (localOnly()) return { token, clientFeatures: [], signIn: { localMcp: { servers: [], values: {} }, accounts: [] } }
    throw new Error('Sign in to Nexus to run Code sessions.')
  }

  async start() {
    if (process.platform === 'win32') return this.set({ state: 'unsupported', reason: 'Local sessions need macOS or Linux. Use cloud sessions on Windows.' })
    if (!this.auth.scope() && !localOnly()) return this.set({ state: 'signed-out' })
    this.set({ state: 'starting' })
    try {
      await this.ensureRunning()
    } catch (e) {
      if ((e as { held?: boolean }).held) return this.set({ state: 'held-by-gpui' })
      return this.set({ state: 'no-service', reason: (e as Error).message })
    }
    this.link?.close()
    const p = servicePaths()
    this.link = new HostLink({
      name: 'local',
      open: async () => {
        // A service that stopped while idle starts again on reconnect.
        await this.ensureRunning()
        // `ws+unix:` keeps the request path after the second colon. `ws` sends no Origin: the host refuses one.
        return new WebSocket(`ws+unix://${p.socket}:/`, { perMessageDeflate: false })
      },
      hello: async () => this.hello(),
      onStatus: (link) => this.set({ state: 'link', link }),
      onPush: this.onPush,
      fatal: (error) => /Wrong token|protocol|sign-in|Sign in|organization/i.test(error),
    })
    this.link.start()
  }

  /** A new token or organization: tell the running service instead of reconnecting. */
  async signedIn() {
    const scope = this.auth.scope()
    if (this.link?.ready && scope && this.auth.gateway.token) {
      await this.link.call('host_sign_in', { gateway: this.auth.gateway.base, token: this.auth.gateway.token, scope, accounts: [] })
    } else {
      await this.start()
    }
  }

  stop() {
    this.link?.close()
    this.link = null
  }
}
