import { type ChildProcess, spawn } from 'node:child_process'
import { closeSync, mkdirSync, openSync, readFileSync, rmSync, statSync, truncateSync, writeFileSync, writeSync } from 'node:fs'
import { connect } from 'node:net'
import { dirname, join } from 'node:path'
import WebSocket from 'ws'
import type { Holding, LocalProblem, LocalUpdate, LocalView } from '@shared/contract'
import { CallError, Client, type Transport } from '@shared/nexus-kit/protocol/client'
import type { AgentStatus, OperationName, Operations } from '@shared/nexus-kit/protocol/types'
import type { Auth } from './auth'
import type { CoreServer } from './core'
import { dropOlderPrograms, lastingProgram, movesAway } from './engineProgram'
import { type Ask, atWork, type Hello, LOOK_MS, ours, QUIET_MS, reserve, saysItself, UNSURE_MS, versionOf, workOf } from './engineUpdate'
import { engineKeeps, keepsNoMore, keepsNow } from './lastAccount'
import { runsByOrg } from './liveRuns'
import { log } from './log'
import { logSince, problemOf, refusedPath, whyItFailed } from './localFailure'
import { APP_ID, closedToAgents, installedGpuiBinary, privateFolder, serviceAddress, servicePaths } from './paths'
import { useFile } from './tokens'
import { foldersNow, settingsPath } from './settings'

// The engine on this computer, with a home of its own (./paths.ts): never the service or the sessions of the installed
// Nexus app, though it may run from that app's binary.
// This finds it, starts it when it is not running, and signs it in. The windows talk to it over the core protocol
// (./core.ts), and only once it is signed in.

const POLL_MS = 50
const START_WAIT_MS = 20_000
/** An engine ends its agents first. */
const STOP_WAIT_MS = 15_000
/** One that the person's update asked to stop, as long as today's Desktop waits. */
const UPDATE_STOP_MS = 60_000
/** A credential store can be slow. */
const FORGET_WAIT_MS = 20_000
/** How long a new engine may take from its address to its first answer. */
const LISTEN_WAIT_MS = 10_000
/** How long one look waits for another engine to let go of the lock, or to answer. A killed one takes a moment. */
const LOCK_WAIT_MS = 3_000
/** How often an engine is started again because another one still had the lock. */
const LOCK_TRIES = 5
/** The app that started an engine writes its note a moment after the engine answers. One with no note by then has none. */
const NOTE_WAIT_MS = 1_000
/** An engine of this computer takes a connection at once, or it is stuck. */
const ANSWER_WAIT_MS = 2_000
const IDLE_EXIT_SECS = 900
const LOG_CAP = 1 << 20

/**
 * What the engine gets from our environment.
 * - Nothing of Nexus's, npm's or Electron's: started from a terminal in the installed app, `NEXUS_RUN` would end our
 *   engine with that app's session, and the rest would reach every agent.
 * - The installed app's binary, run as our engine, would sign itself in with that app's token until we hand it ours.
 *   With its keychain in memory it finds none: the sign-in comes from `signInEngine` only.
 * - Our own engine (`own`) keeps the values of the person's MCP servers, and the sign-in that we ask it to keep, in a
 *   store that lasts: in memory they would be gone with the engine. Never in ours (./tokens.ts): it has a name of its own there, and on Linux a file of its own,
 *   beside its settings. So it cannot find our sign-in, and the two never write over each other.
 * - The engine's word for "sessions run without an account" (`NEXUS_BYO_PROVIDERS`), signed in or not: with it those
 *   sessions stay in the list of the person who signs in later.
 */
export const engineEnv = (env: NodeJS.ProcessEnv = process.env, own = false): NodeJS.ProcessEnv => ({
  NEXUS_BYO_PROVIDERS: '1',
  ...Object.fromEntries(Object.entries(env).filter(([name]) => KEPT.test(name) || !/^(NEXUS_|ELECTRON_|npm_|INIT_CWD$)/i.test(name))),
  NEXUS_DESKTOP_KEYCHAIN: own ? (useFile(env) ? 'file' : 'os') : 'memory',
  NEXUS_DESKTOP_KEYCHAIN_SERVICE: `${APP_ID}.engine`,
})
/** A program of the system that ends at once, whatever it is asked. */
const SERVES_NOTHING = process.platform === 'win32' ? `${process.env.SystemRoot ?? 'C:\\Windows'}\\System32\\where.exe` : '/usr/bin/true'
/** The person's own choice of the agent sandbox. Dev: where an agent's program is, and the word above switched off. */
const KEPT = /^NEXUS_(BYO_PROVIDERS|DESKTOP_AGENT_SANDBOX|[A-Z]+_BIN)$/

/** The first release whose engine has the calls this app makes: beta.4 cannot add a project (`npm run core:check`). */
export const OLDEST_ENGINE = '0.15.3-beta.5'

/** Whether release `one` came before `other`. A beta comes before its release. */
export function olderThan(one: string, other: string): boolean {
  const parts = (text: string) => {
    const [, a, b, c, beta] = /^v?(\d+)\.(\d+)\.(\d+)(?:-[a-z]+\.?(\d+))?/i.exec(text) ?? []
    return a === undefined ? undefined : [Number(a), Number(b), Number(c), beta === undefined ? Infinity : Number(beta)]
  }
  const [mine, theirs] = [parts(one), parts(other)]
  // A build with no release number is somebody's own.
  if (!mine || !theirs) return false
  const at = mine.findIndex((part, i) => part !== theirs[i])
  return at >= 0 && mine[at]! < theirs[at]!
}

/** An engine takes no other address, and would not start with it: https, or http on this computer (nexus `gateway_address`). */
export function mayName(gateway: string): boolean {
  try {
    const { protocol, hostname, username, password, search, hash } = new URL(gateway)
    const here = hostname === 'localhost' || hostname === '[::1]' || /^127\.\d+\.\d+\.\d+$/.test(hostname)
    return (protocol === 'https:' || (protocol === 'http:' && here)) && !username && !password && !search && !hash
  } catch {
    return false
  }
}

/**
 * What the engine is started with. With `--settings` it keeps the person's settings of it, and changes them for us. With
 * `--gateway` too it signs in to no other, and can keep the sign-in. An older one passes over both.
 */
export function engineArgs(gateway: string | undefined): string[] {
  const p = servicePaths()
  const { worktrees, reviews } = foldersNow()
  const named = gateway && mayName(gateway) ? ['--gateway', gateway] : []
  return ['--data', p.data, '--socket', p.socket, '--worktrees', worktrees, '--reviews', reviews, '--settings', settingsPath(), ...named, '--idle-exit', String(IDLE_EXIT_SECS), ...closedToAgents()]
}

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

/** Windows keeps the lock's file unreadable while the service holds it, so there a refused read says that it runs. */
export function lockHeld(path: string, platform = process.platform, read: (path: string) => string = (one) => readFileSync(one, 'utf8')): boolean {
  if (platform !== 'win32') {
    const pid = lockPid(path)
    return pid !== null && pidAlive(pid)
  }
  try {
    read(path)
    return false
  } catch (error) {
    return ['EBUSY', 'EPERM', 'EACCES'].includes((error as NodeJS.ErrnoException).code ?? '')
  }
}

/** The service runs when a live process holds its lock, and it says where it listens and has a token. */
function serviceRunning(p = servicePaths()) {
  return lockHeld(p.hostLock) && serviceAddress(p) !== null && readToken(p) !== null
}

/** The service runs and takes connections. One on its way out, or not ready yet, still has its lock and its address there. */
async function serviceAnswers(p = servicePaths()): Promise<boolean> {
  const address = serviceRunning(p) && serviceAddress(p)
  if (!address) return false
  return new Promise((done) => {
    const socket = address.socket ? connect(address.socket) : connect(Number(new URL(address.url).port), '127.0.0.1')
    const over = (answers: boolean) => (socket.destroy(), done(answers))
    socket.setTimeout(ANSWER_WAIT_MS, () => over(false))
    socket.once('connect', () => over(true)).once('error', () => over(false))
  })
}

function readToken(p = servicePaths()): string | null {
  try {
    const t = readFileSync(p.token, 'utf8').trim()
    return t.length >= 32 ? t : null
  } catch {
    return null
  }
}

/** The older app runs sessions in its own process. The store lock holds no pid, so read why the service refused to start. */
function heldByGpui(p = servicePaths()) {
  try {
    const tail = readFileSync(p.log, 'utf8').slice(-4000)
    return /owns these Code sessions/.test(tail.split('starting the service from Nexus').pop() ?? tail)
  } catch {
    return false
  }
}

/** Dev only: an engine that is already there, such as the fake one of `npm run dev:fake`. It needs no sign-in. */
const devEngine = (packaged: boolean) => (packaged ? undefined : process.env.NEXUS_ELECTRON_ENGINE_URL)

const NOT_ALLOWED = "Your organization doesn't allow sessions on this computer."
const FAILED: readonly LocalView['state'][] = ['not-allowed', 'signed-out', 'unsupported', 'no-service', 'held-by-gpui', 'refused', 'no-engine', 'update-waits']

export class LocalService {
  view: LocalView = { state: 'starting', error: null }
  #listeners = new Set<(view: LocalView) => void>()
  /** Our own connection. It signs the engine in again each time the engine comes back. */
  #client: Client | undefined
  #devEngine: string | undefined
  /** The engine this app started, when it did. */
  #child: ChildProcess | undefined
  /** Why the last start of the engine failed. Undefined once one is running. */
  #problem: LocalProblem | undefined
  /** The start of the engine that is under way. Two at once would be two engines. */
  #starting: Promise<void> | undefined
  /** One that makes way is on its way out. A connection that asks for the next one meanwhile waits for that. */
  #ending: Promise<void> | undefined
  /** `start()` counts: a later one takes over from the one before it. */
  #turn = 0
  #line: Promise<unknown> = Promise.resolve()
  /** The running engine makes way at the next start: it agreed, or the person pressed. */
  #mayStop = false
  /** The engines this app replaced. One that is there again is another app's, and the two must not take turns. */
  #replaced = new Set<string>()
  #wanted: Promise<string | undefined> | undefined
  #look: ReturnType<typeof setTimeout> | undefined
  /** What the update waits for, while the old engine serves. */
  #waits: LocalUpdate | undefined
  /** Whether sessions may be on this computer. Undefined: the policy is still being read. */
  #allowed: boolean | undefined
  /** What comes before each start of an engine, while none works with the store. */
  before: () => Promise<void> = async () => {}
  /** After each sign-in of the engine, once it is ready: a new account forgets what it was handed before (./remote.ts). */
  signedIn: () => Promise<void> = async () => {}
  /** The engine was started for another Gateway and made way. Once: a second refusal is an error. */
  #moved = false
  /** The person signed out, and the engine could not remove what it kept. */
  #left = false
  /** How many sessions of the account before have an agent that did not end yet. The engine goes on trying. */
  #still = 0
  /** Its store of sign-ins and keys never opens again. */
  #broken = false
  /** The installed app's sessions could not be read (./carry). It holds until the next start. */
  #misses = false

  constructor(
    private readonly auth: Auth,
    private readonly bundledHost: string | null,
    private readonly app: { version: string; packaged: boolean; /** The administrator's word. Absent: they are allowed. */ allowed?: Promise<boolean> },
    private readonly startWait = START_WAIT_MS,
    /** For the checks: how old is too old, how soon a quiet moment comes, and how long unsure work may go on. */
    private readonly update: { tooOld?(version: string): boolean; look?: number; quiet?: number; unsure?: number } = {},
  ) {
    this.#devEngine = devEngine(app.packaged)
    this.#allowed = app.allowed ? undefined : true
    void app.allowed?.then((allowed) => {
      this.#allowed = allowed
      if (!allowed) this.#set('not-allowed')
    })
  }

  onChange(listener: (view: LocalView) => void) {
    this.#listeners.add(listener)
  }

  #set(state: LocalView['state'], error: string | null = null, problem?: LocalProblem, update?: LocalUpdate) {
    const [left, still, broken, misses] = [this.#left, this.#still, this.#broken, this.#misses]
    if (state === this.view.state && error === this.view.error && problem === this.view.problem && left === !!this.view.signInLeft && still === (this.view.stillRunning ?? 0) && broken === !!this.view.storeBroken && misses === !!this.view.missesInstalled && JSON.stringify(update) === JSON.stringify(this.view.update)) return
    this.view = { state, error, ...(problem && { problem }), ...(update && { update }), ...(left && { signInLeft: true }), ...(still && { stillRunning: still }), ...(broken && { storeBroken: true }), ...(misses && { missesInstalled: true }) }
    for (const listener of [...this.#listeners]) listener(this.view)
  }

  missesInstalled() {
    this.#misses = true
    const { state, error, problem, update } = this.view
    this.#set(state, error, problem, update)
  }

  /** The program and arguments that run the service: our own engine, else the one inside the installed Nexus app. */
  async #command(): Promise<{ program: string; args: string[]; own: boolean } | null> {
    const p = servicePaths()
    const common = engineArgs(this.auth.engineSignIn()?.gateway ?? this.auth.gateway?.base)
    // The engine offers its sessions terminals only when it knows the program that serves the agent's tools
    // (`--app-program`, run with `--mcp`). The bundled engine serves them itself, as on a server.
    if (this.bundledHost) {
      const program = this.app.packaged && movesAway() ? await lastingProgram(this.bundledHost, p.data) : this.bundledHost
      return { program, args: ['local', ...common, '--app-program', program], own: true }
    }
    // The installed app's program reads that app's settings (hooks), and its pull request tools write to them. The
    // agents' tools come from `--app-program`, so it gets one that serves none: our agents have no Nexus tools there,
    // and nothing of that app changes. With no program at all, the engine would offer no terminals.
    const installed = installedGpuiBinary()
    if (installed) return { program: installed, args: ['service', ...common, '--app-program', SERVES_NOTHING], own: false }
    return null
  }

  #ensureRunning(): Promise<void> {
    return (this.#starting ??= (this.#ending ?? Promise.resolve()).then(() => this.#run()).finally(() => (this.#starting = undefined)))
  }
  async #run(): Promise<void> {
    try {
      await this.#startEngine()
      this.#problem = undefined
    } catch (error) {
      if (error instanceof EngineFailed) this.#problem = error.problem
      throw error
    }
  }

  async #startEngine(): Promise<void> {
    const p = servicePaths()
    // The socket may be in a folder for temporary files, where others can make folders too: ours or nobody's.
    const notOurs = () => new EngineFailed(problemOf('no-permission', p.log, '', dirname(p.socket)))
    if (await serviceAnswers(p)) {
      if (!privateFolder(dirname(p.socket))) throw notOurs()
      return
    }
    // The one place where an engine starts, and where anything is written for it or copied from the installed app.
    if (!(this.#allowed ?? (await this.app.allowed))) throw new Error(NOT_ALLOWED)
    const cmd = await this.#command()
    if (!cmd) throw new EngineFailed(problemOf('not-installed', p.log))
    for (const folder of [dirname(p.socket), dirname(p.hostLock), dirname(settingsPath())]) {
      try {
        mkdirSync(folder, { recursive: true, mode: 0o700 })
      } catch (error) {
        const code = (error as NodeJS.ErrnoException).code
        const why = whyItFailed({ said: '', spawnError: code, code: null, signal: null, running: false })
        throw new EngineFailed(problemOf(why, p.log, (error as Error).message, folder))
      }
    }
    if (!privateFolder(dirname(p.socket))) throw notOurs()
    try {
      if (statSync(p.log).size > LOG_CAP) truncateSync(p.log, 0)
    } catch {
      // No log yet.
    }
    // The lock says whose turn it is, and the engine itself has the last word about it: it ends when another one has the
    // lock. So there are never two, also when the number in the lock's file is by now some other program's.
    const until = Date.now() + this.startWait
    for (let tries = 1; ; tries++) {
      for (const free = Math.min(until, Date.now() + LOCK_WAIT_MS); lockHeld(p.hostLock) && Date.now() < free; await new Promise((r) => setTimeout(r, POLL_MS))) if (await serviceAnswers(p)) return
      if (await serviceAnswers(p)) return
      try {
        // No engine of ours works with the store now.
        await this.before()
        return await this.#launch(cmd)
      } catch (error) {
        if (!(error instanceof EngineFailed) || error.problem.why !== 'already-running' || tries === LOCK_TRIES || Date.now() > until) throw error
        log('info', 'another service still had the lock: starting again')
      }
    }
  }

  /** Starts an engine and waits until one answers. */
  async #launch(cmd: { program: string; args: string[]; own: boolean }): Promise<void> {
    const p = servicePaths()
    let err: number
    try {
      err = openSync(p.log, 'a', 0o600)
    } catch (error) {
      throw new EngineFailed(problemOf('no-permission', p.log, (error as Error).message, p.log))
    }
    writeSync(err, `\n-- starting the service from Nexus (Electron) at ${new Date().toISOString()}\n`)
    const from = statSync(p.log).size
    log('info', `starting the service: ${cmd.program}`)
    let spawnError: string | undefined
    let child: ChildProcess | undefined
    try {
      child = spawn(cmd.program, cmd.args, { detached: true, windowsHide: true, stdio: ['ignore', 'ignore', err], env: engineEnv(process.env, cmd.own) })
      child.on('error', (error: NodeJS.ErrnoException) => (spawnError = error.code ?? error.message))
      child.unref()
      this.#child = child
    } catch (error) {
      spawnError = (error as NodeJS.ErrnoException).code ?? (error as Error).message
    } finally {
      closeSync(err)
    }
    // Nobody is signed in to a new engine, unless it kept a sign-in. The note is written once it has the lock, so it is never about one that ends
    // because another has it. Windows does not show whose the lock is: there the other's note comes back.
    const windows = process.platform === 'win32'
    const noted = () => this.#keepEngine({ pid: child!.pid!, free: !engineKeeps(), left: {} })
    if (child?.pid) {
      const mine = child
      const before = windows ? this.#keptEngine() : undefined
      if (windows) noted()
      child.once('exit', () => {
        if (this.#child === mine) this.#child = undefined
        // Only one that still runs has the lock. After any other, the note about ours stays as it is.
        if (before && pidAlive(before.pid) && this.#keptEngine()?.pid === mine.pid) this.#keepEngine(before)
      })
    }
    const ended = () => child!.exitCode !== null || child!.signalCode !== null
    const deadline = Date.now() + this.startWait
    while (Date.now() < deadline && !spawnError) {
      await new Promise((r) => setTimeout(r, POLL_MS))
      if (await serviceAnswers(p)) {
        if (!windows && child?.pid && lockPid(p.hostLock) === child.pid) noted()
        if (cmd.own) dropOlderPrograms(cmd.program, p.data)
        return
      }
      if (ended()) break
    }
    // Another app's may have come between two looks.
    if (await serviceAnswers(p)) return
    if (heldByGpui(p)) throw new HeldByGpui()
    const said = logSince(p.log, from)
    const running = !!child && !spawnError && !ended()
    const why = whyItFailed({ said, spawnError, code: child?.exitCode ?? null, signal: child?.signalCode ?? null, running })
    // One that never answered would hold the lock against the next try.
    if (running) child!.kill('SIGKILL')
    const details = said || (spawnError ? `${cmd.program}: ${spawnError}` : `${cmd.program} ended with ${child?.signalCode ?? child?.exitCode ?? 'no word'}.`)
    throw new EngineFailed(problemOf(why, p.log, details, why === 'no-permission' ? (refusedPath(said) ?? (spawnError ? cmd.program : p.data)) : undefined))
  }

  /** Our last engine, and whether nobody was signed in to it since it started. It outlives this app, so a file says it. */
  #engineFile = () => join(servicePaths().data, 'run', 'engine.json')
  #keepEngine(engine: KeptEngine) {
    try {
      writeFileSync(this.#engineFile(), JSON.stringify(engine), { mode: 0o600 })
    } catch {
      // Not known then, which counts as signed in.
      rmSync(this.#engineFile(), { force: true })
    }
  }
  #keptEngine(): KeptEngine | undefined {
    try {
      const { pid, free, org, left } = JSON.parse(readFileSync(this.#engineFile(), 'utf8')) as Partial<KeptEngine>
      return Number.isInteger(pid) && pid! > 0 ? { pid: pid!, free: free === true, org, left } : undefined
    } catch {
      return undefined
    }
  }

  /** The note about the engine that runs now. Windows does not let the lock be read while it is held. */
  #runningEngine(): KeptEngine | undefined {
    const engine = this.#keptEngine()
    return engine && (process.platform === 'win32' ? pidAlive(engine.pid) : lockPid(servicePaths().hostLock) === engine.pid) ? engine : undefined
  }

  /** The same, for an engine that another app may have started this moment: it has no note yet. */
  async #notedEngine(): Promise<KeptEngine | undefined> {
    for (const until = Date.now() + NOTE_WAIT_MS; !this.#runningEngine() && serviceRunning() && Date.now() < until; ) await new Promise((r) => setTimeout(r, POLL_MS))
    return this.#runningEngine()
  }

  /** What may hold an update in the organizations that the engine does not show now. */
  #elsewhere(): Holding[] {
    const left = this.#runningEngine()?.left
    // An app from before these notes started it, or another app did.
    if (!left) return [{ kind: 'unknown', elsewhere: true }]
    return Object.values(left).flat().map((kind) => ({ kind, elsewhere: true }))
  }

  /**
   * Notes what the person leaves in the organization that the engine still shows, before it is signed in to `org`.
   * Answers how to say that the engine did (true) or did not (false).
   */
  async #leave(client: Client, org: string): Promise<(signedIn: boolean) => void> {
    const engine = this.#runningEngine()
    if (!engine) return () => {}
    const { pid, left, org: before } = engine
    if (left && before && before !== org) {
      // One that does not answer may hold anything.
      const found = await ours(client).catch((): Holding[] => [{ kind: 'work' }])
      if (saysItself(client)) delete left[before]
      else left[before] = [...new Set(found.map(({ kind }) => kind))]
    }
    this.#keepEngine({ pid, free: false, left, org })
    return (signedIn) => {
      if (signedIn && left) delete left[org]
      this.#keepEngine({ pid, free: false, left, org: signedIn ? org : before })
    }
  }

  /** Our own connection, for a few calls. */
  #ownClient = (answerMs?: number) =>
    new Client({ client: { name: 'nexus-desktop-electron', version: this.app.version }, tokens: () => this.#token(), ...(answerMs && { timings: { answerMs } }) }, wsTransport(() => this.#socket()))

  /** The person signed out: the engine that runs, or one started for this, signs out too and forgets what it kept. */
  async #forget(): Promise<void> {
    await this.#ensureRunning()
    const client = this.#ownClient(FORGET_WAIT_MS)
    try {
      await client.call('ping', {})
      await this.#signOut(client)
    } finally {
      client.close()
    }
  }
  /** The engine first stops the account's agents, if it says so (`stopsAgents`). For any other one `#endSignedIn` ends it. */
  async #signOut(client: Client): Promise<void> {
    const engine = await this.#notedEngine()
    // An engine that keeps none signs in with nothing that another one kept, so nobody is signed in to it unless we did
    // that. The note stays for the next one that can.
    if (!has(client, 'keepSignIn')) {
      if (engine?.left && !engine.org) this.#keepEngine({ ...engine, free: true })
      return
    }
    const said = engine?.free ? undefined : await this.#leave(client, '')
    let answered = false
    try {
      const { storeError, storeErrorCode, stillRunning } = await client.call('signOutEngine', {}).catch((error: unknown) => {
        answered = error instanceof CallError && error.kind === 'refused'
        throw error
      })
      answered = true
      if (storeError) log('warn', `the service's sign-out: ${storeError}`)
      // Signed out, the page has no engine to ask. The next sign-in says it again.
      if (this.auth.goesWithout) this.#broken = isBroken(client, storeErrorCode)
      this.#stillRuns(stillRunning)
      keepsNoMore()
    } finally {
      // Refused, it is signed out all the same, and only its next start may sign in again.
      said?.(true)
      const now = answered && stopsAgents(client) && this.#runningEngine()
      if (now) this.#keepEngine({ ...now, free: true })
    }
  }
  #stillRuns(sessions: readonly string[] = []) {
    this.#still = sessions.length
    if (sessions.length) log('warn', `the service is still stopping the agents of ${sessions.join(', ')}`)
  }

  /**
   * An engine from before `signOutStopsAgents` still runs the person's agents after a sign-out. So it makes way for a
   * new one, unless it is known that nobody is signed in to it and nothing of an account runs there.
   */
  #freeEngine = () => this.#whileEnding(this.#endSignedIn())
  async #endSignedIn(): Promise<void> {
    const p = servicePaths()
    if (!serviceRunning(p)) return
    const engine = await this.#notedEngine()
    if (engine?.free || !serviceRunning(p)) return
    const old = lockPid(p.hostLock)
    // Windows does not show whose the lock is, but the note says which one ran.
    const gone = () => (process.platform === 'win32' ? !!engine && !pidAlive(engine.pid) : lockPid(p.hostLock) !== old)
    if (engine && !this.#child) process.kill(engine.pid, 'SIGTERM')
    else this.#stopEngine()
    for (const deadline = Date.now() + STOP_WAIT_MS; Date.now() < deadline; ) {
      // Another app of this person may start the next engine at once. That one has the lock then, and the old one is gone:
      // it is signed out like any other, before it is shown (`#signIn`).
      if (!lockHeld(p.hostLock) || gone()) return
      await new Promise((r) => setTimeout(r, POLL_MS))
    }
    throw new EngineFailed(problemOf('no-answer', p.log, "Nexus couldn't close the background service of your last sign-in."))
  }

  /** Opens a socket to the service. One that stopped while idle starts again. `ws` sends no Origin: the service refuses one. */
  async #socket(): Promise<WebSocket> {
    if (this.#devEngine) return new WebSocket(this.#devEngine, { perMessageDeflate: false })
    await this.#ensureRunning()
    const address = serviceAddress()
    if (!address) throw new Error("Couldn't find the address of the background service.")
    return openService(address)
  }

  #token(): string {
    if (this.#devEngine) return 'fake'
    const token = readToken()
    if (!token) throw new Error('The background service is still starting. Try again in a moment.')
    return token
  }

  /** One call in version 1 of the service's protocol, on a connection of its own, for what version 2 has no word for. */
  async v1<T>(call: string, args: Record<string, unknown>): Promise<T> {
    const { socket, token } = await this.v1Line()
    return v1Call(socket, token, call, args) as Promise<T>
  }

  /** A connection of the host's own that has not said hello yet, and the token for it. */
  async v1Line(): Promise<{ socket: WebSocket; token: string }> {
    if ((await this.#settled()).state !== 'ready') throw new Error("The background service on this computer isn't running.")
    return { socket: await this.#socket(), token: this.#token() }
  }

  /**
   * How many agents run in each organization of the person signed in now, by the organization the engine knows (./liveRuns.ts).
   * Asked when a menu shows it. Nothing while the engine is not ready for them: during a start it may still work for the
   * one before.
   */
  async liveRuns(): Promise<Record<string, number>> {
    const signIn = this.auth.engineSignIn()
    if (!signIn || this.view.state !== 'ready') return {}
    const { liveRuns } = await this.v1<{ liveRuns?: unknown }>('host_status', {})
    // The person may have changed while it answered.
    return this.view.state === 'ready' && this.auth.engineSignIn()?.person === signIn.person ? runsByOrg(liveRuns, signIn.gateway) : {}
  }

  /** One call of the core protocol, for the host itself. */
  async ask<Name extends OperationName>(name: Name, args: Operations[Name]['args']): Promise<Operations[Name]['answer']> {
    if ((await this.#settled()).state !== 'ready') throw new Error("The background service on this computer isn't running.")
    // A dev engine needs no sign-in, so there is no connection of ours yet.
    this.#client ??= this.#ownClient()
    return this.#client.call(name, args)
  }

  /** The agents of this computer, read once, until Claude Code's plan is known: the engine starts each to read it. */
  async agents(): Promise<readonly AgentStatus[] | undefined> {
    if (this.view.state !== 'ready') return undefined
    this.#client ??= this.#ownClient()
    const client = this.#client
    return new Promise((resolve) => {
      let last: readonly AgentStatus[] | undefined
      const over = () => (clearTimeout(timer), watch.end(), resolve(last))
      const timer = setTimeout(over, 20_000)
      const watch = client.watchAgents({}, (item) => {
        if (item.kind === 'push') last = item.push.agents
        if (item.kind === 'ended' || last?.some(({ agent, checkedAt }) => agent === 'claude' && checkedAt)) setTimeout(over)
      })
    })
  }

  /** Whether the engine that this app is signed in to has this word. */
  offers = (feature: string) => !!this.#client && has(this.#client, feature)

  /** Resolves when the engine can take the windows' calls, or cannot for a reason. */
  #settled(): Promise<LocalView> {
    if (this.view.state !== 'starting') return Promise.resolve(this.view)
    return new Promise((resolve) => {
      const listener = (view: LocalView) => {
        if (view.state === 'starting') return
        this.#listeners.delete(listener)
        resolve(view)
      }
      this.#listeners.add(listener)
    })
  }

  /** The engine as a server of the core protocol, for the windows. They wait until it is signed in. */
  core(): CoreServer {
    return {
      name: 'local',
      open: () => this.#socket(),
      token: async () => {
        const { state } = await this.#settled()
        // The window connects again when the state changes.
        if (FAILED.includes(state)) return null
        if (state !== 'ready') throw new Error("The background service on this computer isn't running.")
        return this.#token()
      },
    }
  }

  /**
   * The same person went to another organization of theirs. The engine that runs signs in there on the connection it
   * has: the windows keep it, and its agents work on (the engine stops them only for somebody else, `person`). Without
   * an engine that is ready, it starts over.
   */
  async moved(): Promise<void> {
    const client = this.#client
    if (!client || this.view.state !== 'ready' || !this.auth.engineSignIn()) return this.start()
    await this.#signIn(client)
  }

  /** Starts over: at launch, on "Try again", and when the person changes. */
  async start(): Promise<void> {
    const turn = ++this.#turn
    this.stop()
    if (this.#allowed === undefined) {
      await this.app.allowed
      if (turn !== this.#turn) return
    }
    const signedIn = !!this.auth.engineSignIn()
    // Only the person's own choice signs the engine out. A sign-in that ended by itself stops nobody's work: they may be
    // back in a moment, and before it works for somebody else the engine stops their agents (`person`).
    const leaves = !signedIn && (this.auth.goesWithout || this.auth.leftAccount)
    if (!this.#allowed) return this.#windDown(turn, leaves)
    if (this.#devEngine) return this.#set('ready')
    this.#left = false
    this.#still = 0
    this.#broken = false
    // First of all: the windows show nothing of the account from here on.
    if (signedIn || this.auth.goesWithout) this.#set('starting', null, this.view.problem)
    else this.#set('signed-out')
    if (leaves && (engineKeeps() || (serviceRunning() && !this.#runningEngine()?.free))) {
      await (this.#line = this.#line.then(() => (turn === this.#turn ? this.#forget() : undefined)).catch((error: Error) => log('warn', `the service's sign-out: ${error.message}`)))
      if (turn !== this.#turn) return
      this.#left = engineKeeps()
    }
    if (!signedIn && !this.auth.goesWithout) {
      if (leaves) await (this.#line = this.#line.then(() => (turn === this.#turn ? this.#freeEngine() : undefined)).catch((error: Error) => log('warn', `the service: ${error.message}`)))
      return turn === this.#turn ? this.#set('signed-out') : undefined
    }
    // One after the other: an engine that makes way must be gone before anybody asks for the next.
    const ready = this.#line.then(async () => {
      if (turn !== this.#turn) return undefined
      if (this.auth.goesWithout) await this.#freeEngine()
      return this.#rightEngine()
    })
    this.#line = ready.catch(() => {})
    let old: OldEngine | undefined
    try {
      old = await ready
    } catch (error) {
      if (turn !== this.#turn) return
      if (error instanceof HeldByGpui) return this.#set('held-by-gpui')
      const p = servicePaths()
      const problem = error instanceof EngineFailed ? error.problem : problemOf('no-answer', p.log, (error as Error).message)
      return this.#set(problem.why === 'not-installed' || problem.why === 'too-old' ? 'no-engine' : 'no-service', null, problem)
    }
    if (turn !== this.#turn) return
    this.#waits = old && { waitsFor: old.waitsFor }
    if (old) this.#watch(old)
    if (old?.tooOld) return this.#set('update-waits', null, undefined, this.#waits)
    const client = this.#ownClient()
    this.#client = client
    client.statusChanges((status) => {
      if (this.#client !== client) return
      if (status.kind === 'up') void this.#signIn(client)
      // An engine that ended and cannot start again is not "reconnecting".
      else if (status.kind === 'waiting') this.#problem ? this.#set('no-service', null, this.#problem) : this.#set('offline', 'The connection to the background service dropped.')
      else if (status.kind === 'stopped') this.#set('refused', status.error?.message ?? 'The background service rejected this app.')
    })
  }

  /**
   * No session may be on this computer. An engine from before that ends what it works on, and nobody here uses it. Then
   * it goes. What is on the disk stays. A sign-out reaches it too, but starts none.
   */
  #windDown(turn: number, leaves: boolean) {
    this.#set('not-allowed')
    /** Since when nobody can tell whether it works. */
    let unsure: number | undefined
    const out = async () => {
      if (turn !== this.#turn || !leaves || !serviceRunning() || this.#runningEngine()?.free) return
      await this.#forget()
      await this.#freeEngine()
    }
    const look = async () => {
      if (turn !== this.#turn || !serviceRunning()) return
      try {
        const { is, since } = await this.#atWork()
        if (turn !== this.#turn) return
        if (is === 'unsure') unsure ??= since ?? Date.now()
        else unsure = undefined
        if (is === 'rests' || (unsure !== undefined && Date.now() - unsure >= (this.update.unsure ?? UNSURE_MS))) {
          log('info', 'the service ends: sessions are not allowed on this computer')
          return await this.#endEngine()
        }
      } catch (error) {
        log('warn', `the service's end: ${(error as Error).message}`)
      }
      if (turn === this.#turn) this.#look = setTimeout(() => void look(), this.update.look ?? LOOK_MS)
    }
    this.#line = this.#line.then(out).catch((error: Error) => log('warn', `the service's sign-out: ${error.message}`))
    void this.#line.then(look)
  }
  async #atWork() {
    const hello = await this.#hello()
    const client = this.#ownClient(5_000)
    try {
      return await atWork(this.#ask, client, hello, this.#elsewhere())
    } finally {
      client.close()
    }
  }

  /**
   * Runs the engine that this app came with. One from before an update makes way for it, and only when it agrees
   * (./engineUpdate.ts): else it is the answer, and serves on.
   */
  async #rightEngine(): Promise<OldEngine | undefined> {
    const mayStop = this.#mayStop
    this.#mayStop = false
    const found = serviceRunning()
    await this.#ensureRunning()
    const hello = await this.#hello()
    const tooOld = this.#tooOld(hello.version)
    if (!found && !tooOld) return undefined
    if (!found || (tooOld && this.#replaced.has(hello.version))) {
      // The newest there is, and still too old.
      this.#stopEngine()
      throw new EngineFailed(problemOf('too-old', servicePaths().log, `Nexus on this computer is older than ${OLDEST_ENGINE}. Update it.`))
    }
    if (!tooOld && !(await this.#outdated(hello.version))) return undefined
    const waitsFor = mayStop ? [] : await this.#reserve(hello).catch((error: Error): Holding[] => {
      // It answers, so it serves on, and is asked again later.
      log('warn', `the service's update: ${error.message}`)
      return [{ kind: 'work' }]
    })
    if (waitsFor.length) return { version: hello.version, tooOld, waitsFor }
    log('info', `the service ${hello.version} makes way for a newer one`)
    this.#replaced.add(hello.version)
    await this.#endEngine()
    await this.#ensureRunning()
    if (this.#tooOld((await this.#hello()).version)) return this.#rightEngine()
    return undefined
  }

  #tooOld = (version: string) => (this.update.tooOld ?? ((one) => olderThan(one, OLDEST_ENGINE)))(version)

  /** Whether `version` is from before the engine in this app. A newer one stays: it may have changed what is stored. */
  async #outdated(version: string): Promise<boolean> {
    if (!this.bundledHost || this.#replaced.has(version)) return false
    const mine = await (this.#wanted ??= versionOf(this.bundledHost))
    // Two builds of one release differ only in what comes after it.
    return mine !== undefined && mine !== version && !olderThan(mine, version)
  }

  /** What the engine says of itself. A new one has its address a moment before it answers there. */
  async #hello(): Promise<Hello> {
    const ask = async () => v1Hello(await this.#socket(), this.#token())
    for (const until = Date.now() + LISTEN_WAIT_MS; ; await new Promise((r) => setTimeout(r, POLL_MS))) {
      try {
        // Asked twice: after a stall of the computer the time is up here before the answer that waits is read.
        return await ask().catch((error) => (noOneThere(error) ? Promise.reject(error) : ask()))
      } catch (error) {
        if (!noOneThere(error) || Date.now() > until) throw error
      }
    }
  }
  #ask: Ask = async (call, args) => v1Call(await this.#socket(), this.#token(), call, args) as Promise<never>

  /** Asks the engine to make way. Empty: it may be stopped now. */
  async #reserve(hello: Hello): Promise<Holding[]> {
    const client = this.#ownClient(5_000)
    try {
      return await reserve(this.#ask, client, hello, this.#elsewhere())
    } finally {
      client.close()
    }
  }

  /** Looks for the moment when an engine from before an update may go. */
  #watch({ version, tooOld }: OldEngine) {
    const { look = LOOK_MS, quiet = QUIET_MS } = this.update
    const turn = this.#turn
    let still: { used: number | null; since: number } | undefined
    /** What held it when it was last asked to go. */
    let held: Holding[] = []
    let said = ''
    const tell = (waits?: LocalUpdate) => {
      if (turn !== this.#turn) return
      const kinds = [...new Set(waits?.waitsFor.map(({ kind }) => kind))].join(', ') || 'a quiet moment'
      if (kinds !== said) log('info', `the service ${version} makes way after: ${(said = kinds)}`)
      this.#waits = waits
      if (tooOld || this.view.state === 'ready') this.#set(this.view.state, this.view.error, this.view.problem, waits)
    }
    /** Whether to look again. */
    const ask = async (): Promise<boolean> => {
      if (!tooOld && this.view.state !== 'ready') return true
      // It may have ended by itself. The next one is the new one.
      const gone = !serviceRunning() || (await this.#hello()).version !== version
      if (turn !== this.#turn) return false
      if (gone) {
        tell()
        if (tooOld) void this.start()
        return false
      }
      const { waitsFor, used } = await workOf(this.#ask)
      if (waitsFor.length) {
        still = undefined
        held = []
      }
      else {
        if (still?.used !== used) still = { used, since: Date.now() }
        // Nobody can use one that is too old, so there is no quiet moment to wait for.
        if (!tooOld && Date.now() - still!.since < quiet) {
          tell({ waitsFor: held })
          return true
        }
        held = await this.#reserve(await this.#hello())
        waitsFor.push(...held)
        if (turn !== this.#turn) return false
        if (!waitsFor.length) {
          this.#mayStop = true
          void this.start()
          return false
        }
      }
      tell({ waitsFor })
      return true
    }
    const next = () =>
      void (this.#look = setTimeout(
        () =>
          void ask().then(
            (more) => more && turn === this.#turn && next(),
            (error: Error) => (log('warn', `the service's update: ${error.message}`), turn === this.#turn && next()),
          ),
        look,
      ))
    next()
  }

  /** The person's press: what works is stopped, and goes on with the new engine where it can. */
  updateNow(): Promise<void> {
    if (this.view.update) this.#mayStop = true
    return this.start()
  }

  /** Ends an engine that may go, and waits until it is gone. Windows has no signals, so it is asked. */
  #endEngine = () => this.#whileEnding(this.#askToStop())
  /** Nothing starts the next engine until this one is gone: its lock would look like the old one's, which never goes. */
  #whileEnding(over: Promise<void>): Promise<void> {
    this.#ending = over.catch(() => {}).finally(() => (this.#ending = undefined))
    return over
  }
  async #askToStop() {
    const p = servicePaths()
    const address = serviceAddress(p)
    const pid = process.platform === 'win32' ? this.#keptEngine()?.pid : lockPid(p.hostLock)
    this.#child = undefined
    const asked = await (address ? v1Call(openService(address), this.#token(), 'host_stop', {}) : Promise.reject(new Error('unknown'))).then(() => true, (error: Error) => !/^Only |unknown/i.test(error.message))
    if (!asked && pid) process.kill(pid, 'SIGTERM')
    for (const deadline = Date.now() + UPDATE_STOP_MS; Date.now() < deadline; await new Promise((r) => setTimeout(r, POLL_MS))) if (!lockHeld(p.hostLock)) return
    throw new EngineFailed(problemOf('no-answer', p.log, "The background service from before the update didn't stop."))
  }

  /** Only ever the engine of our own home: ours by its lock, or the one we started. */
  #stopEngine() {
    const p = servicePaths()
    const pid = process.platform === 'win32' ? null : lockPid(p.hostLock)
    if (this.#child) this.#child.kill()
    else if (pid && serviceRunning(p)) process.kill(pid, 'SIGTERM')
    this.#child = undefined
  }

  async #signIn(client: Client) {
    const signIn = this.auth.engineSignIn()
    try {
      if (signIn) {
        const { person, ...account } = signIn
        const said = await this.#leave(client, `${signIn.gateway}|${signIn.org}`)
        if (this.#client !== client) return said(false)
        const keep = keeps(client)
        const { storeError, storeErrorCode, stillRunning } = await client.call('signInEngine', { ...account, ...(keep && { keep }), ...(stopsAgents(client) && { person }) }).catch((error: unknown) => {
          // A dropped connection leaves it open whether the engine did.
          if (error instanceof CallError && error.kind === 'refused') said(false)
          throw error
        })
        said(true)
        this.#stillRuns(stillRunning)
        this.#broken = isBroken(client, storeErrorCode)
        this.#moved = false
        // It counts all the same: only the next start of the engine alone has none.
        if (storeError) log('warn', `the service's sign-in: ${storeError}`)
        // Without the wish to keep it, it forgot the one before.
        if (!keep && has(client, 'keepSignIn')) keepsNoMore()
      }
      // Its own start signed it in, where the sign-out did not get through before.
      else if (engineKeeps()) {
        await this.#signOut(client).catch((error: unknown) => {
          if (!(error instanceof CallError) || error.kind !== 'refused') throw error
        })
        this.#left = engineKeeps()
      }
    } catch (error) {
      if (this.#client !== client) return
      if (error instanceof CallError && error.code === 'other_gateway' && !this.#moved) {
        this.#moved = true
        log('info', 'the service was started for another server, and makes way')
        this.stop()
        this.#line = this.#line.then(() => this.#endEngine()).catch((failed: Error) => log('warn', `the service: ${failed.message}`))
        return void this.start()
      }
      // A dropped connection signs in again when it is back.
      if (error instanceof CallError && error.kind !== 'refused') return
      return this.#set('refused', (error as Error).message)
    }
    if (this.#client !== client) return
    this.#set('ready', null, undefined, this.#waits)
    if (signIn) void this.signedIn().catch((error: Error) => log('warn', `after the service's sign-in: ${error.message}`))
  }

  stop() {
    clearTimeout(this.#look)
    const client = this.#client
    this.#client = undefined
    client?.close()
  }
}

const has = (client: Client, feature: string) => !!client.hello()?.features?.includes(feature)
/** Its store of sign-ins and keys never opens again, and it can start a new one. */
const isBroken = (client: Client, code?: string | null) => code === 'store_unreadable' && has(client, 'freshStore')
/** Its sign-out, and its sign-in of somebody else, stop the agents of the account before. */
const stopsAgents = (client: Client) => has(client, 'signOutStopsAgents')
/** Whether the engine shall keep the sign-in, so that schedules and what a restart cut go on without the app. Noted first. */
function keeps(client: Client): boolean {
  // A key from the terminal this app was started in is for this run.
  if (!has(client, 'keepSignIn') || process.env.NEXUS_API_KEY) return false
  try {
    keepsNow()
    return true
  } catch (error) {
    log('warn', `the service keeps no sign-in: ${(error as Error).message}`)
    return false
  }
}

/** An engine from before an update that still works. */
interface OldEngine {
  version: string
  tooOld: boolean
  waitsFor: Holding[]
}
/** Nobody took the connection, or the one who did was on its way out. */
const noOneThere = (error: unknown) => ['ECONNREFUSED', 'ENOENT', 'ECONNRESET', 'EPIPE', 'CLOSED'].includes((error as NodeJS.ErrnoException).code ?? '')

interface KeptEngine {
  pid: number
  free: boolean
  /** The organization it was last signed in to, with its Gateway. */
  org?: string
  /** What the person left in each other organization, as kinds of `Holding`. Absent: an older app wrote this. */
  left?: Record<string, string[]>
}

class HeldByGpui extends Error {}
class EngineFailed extends Error {
  constructor(readonly problem: LocalProblem) {
    super(`The background service didn't start: ${problem.why}.`)
  }
}

/**
 * Not `ws+unix://<file>`: `ws` reads that as an address and turns a space into %20, and on a Mac the file is in
 * "Application Support".
 */
export function openService({ url, socket }: { url: string; socket?: string }): WebSocket {
  return new WebSocket(url, { perMessageDeflate: false, ...(socket && { createConnection: () => connect(socket) }) })
}

const V1_WAIT_MS = 15_000

/** What an engine is. Every version of it answers this hello. */
function v1Hello(socket: WebSocket, token: string): Promise<Hello> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => (socket.terminate(), reject(new Error('The background service did not answer.'))), V1_WAIT_MS)
    socket.on('error', reject)
    socket.on('close', () => (clearTimeout(timer), reject(Object.assign(new Error('The background service closed the connection.'), { code: 'CLOSED' }))))
    socket.on('open', () => socket.send(JSON.stringify({ hello: { token, protocol: 1 } })))
    socket.on('message', (data) => {
      const { hello } = JSON.parse(String(data)) as { hello?: Partial<Hello> }
      resolve({ ...hello, version: hello?.version ?? '' })
      socket.close()
    })
  })
}

/** Says hello, asks once, and hangs up. Pushes are not ours. */
export function v1Call(socket: WebSocket, token: string, call: string, args: Record<string, unknown>): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const over = (end: () => void) => {
      clearTimeout(timer)
      socket.removeAllListeners('message')
      socket.removeAllListeners('close')
      socket.close()
      end()
    }
    const timer = setTimeout(() => over(() => reject(new Error('The background service did not answer.'))), V1_WAIT_MS)
    socket.on('error', (error) => over(() => reject(error)))
    socket.on('close', () => over(() => reject(new Error('The background service closed the connection.'))))
    socket.on('open', () => socket.send(JSON.stringify({ hello: { token, protocol: 1 } })))
    socket.on('message', (data) => {
      const frame = JSON.parse(String(data)) as { id?: number; ok?: unknown; error?: string; hello?: unknown }
      if (frame.error !== undefined && (frame.id === 1 || frame.id === undefined)) return over(() => reject(new Error(frame.error)))
      if (frame.hello) return socket.send(JSON.stringify({ id: 1, call, args }))
      if (frame.id === 1) over(() => resolve(frame.ok))
    })
  })
}

/** Ends one that nobody wants any more. Ended before it is open, it says so as an error, which would end this process if nobody took it. */
const dropSocket = (socket: WebSocket) => socket.on('error', () => {}).terminate()

/** The shared client over `ws`. */
export function wsTransport(open: () => Promise<WebSocket>): Transport {
  return {
    open(events) {
      let socket: WebSocket | undefined
      let over = false
      const end = (code?: number) => {
        if (!over) events.closed(code)
        over = true
      }
      open().then(
        (opened) => {
          if (over) return dropSocket(opened)
          socket = opened
          opened.on('open', () => over || events.open())
          opened.on('message', (data, binary) => over || binary || events.text(data.toString()))
          opened.on('close', (code) => end(code === 1005 || code === 1006 ? undefined : code))
          opened.on('error', (error) => log('warn', `the service: ${error.message}`))
        },
        (error: Error) => {
          log('warn', `the service: ${error.message}`)
          end()
        },
      )
      return {
        send: (text) => socket?.send(text),
        close() {
          over = true
          if (socket?.readyState === WebSocket.CONNECTING) socket.terminate()
          else socket?.close(1000)
        },
      }
    },
  }
}
