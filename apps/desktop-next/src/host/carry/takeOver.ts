import { execFile } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { dirname, isAbsolute, join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { setTimeout as wait } from 'node:timers/promises'
import type { McpServerInput } from '@shared/nexus-kit/protocol/types'
import { newIdempotencyKey } from '@shared/nexus-kit/idempotency-key'
import type { LocalService } from '../local'
import { log } from '../log'
import { configDir, INSTALLED_ID } from '../paths'
import { settingsPath } from '../settings'

// The first starts after an update put this app in the place of the older Nexus app (docs/ARCHITECTURE.md, "Taking the
// older app's place"). What is brought here besides its sessions: its settings, its sign-in and its connectors. Each is
// read from where that app keeps it, and nothing there is changed.
//
// Before the sessions are read, its background service ends: with "Keep agents running" on, it outlives that app's
// window, and its schedules would run beside ours.

type Obj = Record<string, unknown>
const obj = (value: unknown): Obj => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Obj) : {})
function json(path: string): Obj {
  try {
    return obj(JSON.parse(readFileSync(path, 'utf8')))
  } catch {
    return {}
  }
}

/** The settings folders of that app: the one it shares with older Nexus apps, and its own. */
export function oldFolders(env: NodeJS.ProcessEnv = process.env, platform = process.platform, home = homedir()): { shared: string; own: string } {
  const base = env.NEXUS_CARRY_CONFIG ?? (platform === 'darwin' ? join(home, 'Library', 'Application Support') : platform === 'win32' ? (env.APPDATA ?? join(home, 'AppData', 'Roaming')) : env.XDG_CONFIG_HOME && isAbsolute(env.XDG_CONFIG_HOME) ? env.XDG_CONFIG_HOME : join(home, '.config'))
  return { shared: join(base, INSTALLED_ID), own: join(base, 'nexus-desktop-gpui') }
}

// ── What was done already ───────────────────────────────────────────────────────────────────────────────────────────

interface Done {
  settings?: true
  signIn?: true
  connectors?: true
  /** The list of stopped agents that was read, by its time. */
  stopped?: number
}
const doneFile = () => join(configDir(), 'took-over.json')
export const done = (): Done => json(doneFile())
function note(more: Done) {
  mkdirSync(configDir(), { recursive: true, mode: 0o700 })
  writeWhole(doneFile(), JSON.stringify({ ...done(), ...more }))
}
function writeWhole(path: string, text: string) {
  writeFileSync(`${path}.new`, text, { mode: 0o600 })
  renameSync(`${path}.new`, path)
}

// ── The older app's programs ────────────────────────────────────────────────────────────────────────────────────────

const run = (program: string, words: string[]) =>
  new Promise<string>((resolve, reject) => {
    // `lsof` answers 1 when nobody has the file open.
    execFile(program, words, { timeout: 15_000 }, (error, out) => (error && (error as { code?: unknown }).code !== 1 ? reject(error) : resolve(out)))
  })

/** The programs that hold the sessions of `data`, by number. `null`: one does, and nobody says which (Windows). */
export async function holders(data: string, platform = process.platform): Promise<number[] | null> {
  const lock = join(data, 'run', 'workbench.lock')
  if (!existsSync(lock)) return []
  if (platform === 'win32') {
    try {
      readFileSync(lock)
      return []
    } catch {
      return null
    }
  }
  if (platform === 'darwin') return (await run('/usr/sbin/lsof', ['-t', lock])).split('\n').map(Number).filter((pid) => pid > 0)
  // 1: FLOCK  ADVISORY  WRITE 1234 08:01:131 0 EOF
  const { ino } = statSync(lock)
  return readFileSync('/proc/locks', 'utf8')
    .split('\n')
    .map((line) => line.trim().split(/\s+/))
    .filter((words) => words[1] !== '->' && words[5]?.split(':')[2] === String(ino))
    .map((words) => Number(words[4]))
    .filter((pid) => pid > 0)
}

const LEAVES_MS = 60_000
/** One in the front that does not end was opened by the person from another place, and stays. */
const FRONT_MS = 15_000

/**
 * Ends the older app's background service, which first stops its agents as "Quit" there does. True: nobody has its
 * sessions now, and what only one app may have can come.
 */
export async function endOlder(data: string, { look = holders, kill = (pid: number) => void process.kill(pid, 'SIGTERM'), every = 250, leaves = LEAVES_MS, front = FRONT_MS } = {}): Promise<boolean> {
  const started = Date.now()
  let asked: number | undefined
  for (;;) {
    const there = await look(data)
    if (there && !there.length) return true
    const service = Number(readOr(join(data, 'run', 'host.lock')).trim())
    // Its number is in the file, and it holds the sessions: it is no other program that got the number later.
    if (service > 0 && service !== asked && there?.includes(service)) {
      asked = service
      kill(service)
    }
    if (Date.now() - started > (asked ? leaves : front)) return false
    await wait(every)
  }
}
const readOr = (path: string) => {
  try {
    return readFileSync(path, 'utf8')
  } catch {
    return ''
  }
}

// ── Agents that were stopped ────────────────────────────────────────────────────────────────────────────────────────

/** The sessions with an agent at work there. Read before its service ends. */
export function working(data: string): string[] {
  const store = join(data, 'workbench.sqlite3')
  if (!existsSync(store)) return []
  const db = new DatabaseSync(store, { readOnly: true })
  try {
    db.exec('pragma busy_timeout = 5000')
    return (db.prepare("select id from threads where status in ('starting', 'running', 'approval') and archived = 0").all() as { id: string }[]).map(({ id }) => id)
  } catch {
    return []
  } finally {
    db.close()
  }
}

/** The sessions whose agents the update there stopped, as that app wrote them down for its next version. Each list once. */
export function stoppedByUpdate({ own } = oldFolders()): string[] {
  const path = join(own, 'update-recovery.json')
  const at = statSync(path, { throwIfNoEntry: false })?.mtimeMs
  if (!at || done().stopped === at) return []
  note({ stopped: at })
  try {
    const all: unknown = JSON.parse(readFileSync(path, 'utf8'))
    return (Array.isArray(all) ? all : []).map((entry) => obj(obj(entry).session).id).filter((id): id is string => typeof id === 'string')
  } catch {
    return []
  }
}

// ── Settings ────────────────────────────────────────────────────────────────────────────────────────────────────────

/**
 * What the person set there that the engine here reads the same way. Not in it: accounts, servers, organizations, what
 * they allowed (folders, plugins, access from outside), and what goes by a session's id.
 */
const SAME = [
  'gatewayUrl', 'uiUrl', 'agentsApiUrl', 'antigravitySandbox', 'opencodeAllowMcpReads', 'cloudPersonalFiles', 'openBrowserOnServer', 'archiveMerged', 'watchPullRequests', 'settleMerged', 'localSessionHistory', 'worktreesDir', 'reviewsDir', 'worktreeCleanup',
  'branchPrefix', 'hooks', 'keepAgentsRunning', 'orchestration', 'watchNoticeLimit', 'subsessions', 'subsessionsFirstStart', 'subsessionsRunsOn', 'disableCrossAgentSubsessions', 'crossProjectSubsessions', 'subsessionAgents', 'language', 'prFooter', 'answerCardsByVoice', 'voiceProgressNotes',
]

/** Before the first engine here. What was set here already stays. */
export function bringSettings({ shared, own } = oldFolders()) {
  if (done().settings) return
  // The server that was chosen in that app comes before the one of both (its paths.rs, `app_gateway_url`).
  const { gatewayUrl } = json(join(own, 'settings.json'))
  const theirs: Obj = { ...json(join(shared, 'settings.json')), ...(typeof gatewayUrl === 'string' && gatewayUrl && { gatewayUrl }) }
  const ours = json(settingsPath())
  const more = Object.fromEntries(SAME.filter((name) => theirs[name] !== undefined && theirs[name] !== null && ours[name] === undefined).map((name) => [name, theirs[name]]))
  if (Object.keys(more).length) {
    mkdirSync(dirname(settingsPath()), { recursive: true, mode: 0o700 })
    writeWhole(settingsPath(), JSON.stringify({ ...ours, ...more }, null, 2))
  }
  note({ settings: true })
}

// ── What that app keeps in the credential store ─────────────────────────────────────────────────────────────────────

/**
 * Reads one item of the older app. On a Mac main does it: only the program that has that app's name and signature gets
 * it without a question, and it is asked for once. Null: there is none, or it was not given.
 */
export type OldSecret = (account: string) => Promise<string | null>

export const oldSecret = (ask: OldSecret, platform = process.platform, { shared } = oldFolders()): OldSecret => {
  if (platform !== 'linux') return ask
  return async (account) => {
    const kept = json(join(shared, 'vault.json'))[account]
    return typeof kept === 'string' ? kept : null
  }
}

/** The sign-in for `gateway`, once: a person who signs out here stays signed out. Nor when they were signed out there. */
export async function oldSignIn(gateway: string, read: OldSecret, { own } = oldFolders()): Promise<string | null> {
  if (done().signIn) return null
  const token = json(join(own, 'settings.json')).signedOutGateway === gateway ? null : await read(gateway).catch(() => null)
  note({ signIn: true })
  return token || null
}

/** When that app last finished a sign-in to `gateway`, in Unix ms (its paths.rs `signed_in_at`). Its sign-in came over with it. */
export function oldSignedInAt(gateway: string, { own } = oldFolders()): number | null {
  const last = obj(json(join(own, 'settings.json')).lastSignIn)
  return last.url === gateway && typeof last.at === 'number' ? last.at : null
}

// ── Connectors ──────────────────────────────────────────────────────────────────────────────────────────────────────

/** A server as that app's settings have it, for the engine here. Undefined: it came with a plugin, or is not whole. */
export function connector(kept: unknown, values: Obj): { server: McpServerInput; on: boolean } | undefined {
  const { name, enabled, command, args, url, secrets, plugin } = obj(kept)
  if (typeof name !== 'string' || !name || plugin) return undefined
  const at = typeof url === 'string' && url.trim() ? url.trim() : undefined
  const runs = typeof command === 'string' && command.trim() ? command.trim() : undefined
  if (!at && !runs) return undefined
  const mine = obj(values[name])
  return {
    on: enabled !== false,
    server: {
      name,
      runs: at ? { kind: 'url', url: at } : { kind: 'command', command: runs!, args: (Array.isArray(args) ? args : []).filter((one): one is string => typeof one === 'string') },
      // Without its value the server is here, and its page says that the secret is missing.
      secrets: (Array.isArray(secrets) ? secrets : []).filter((one): one is string => typeof one === 'string').map((one) => ({ name: one, ...(typeof mine[one] === 'string' && { value: mine[one] }) })),
    },
  }
}

/** Through the engine, so that it writes the secrets under its own name. Each time it is there, until all are done. */
export async function bringConnectors(engine: Pick<LocalService, 'offers' | 'ask'>, read: OldSecret, { shared } = oldFolders()) {
  if (done().connectors || !engine.offers('mcpServers')) return
  const kept = json(join(shared, 'settings.json')).mcpServers
  const all = Array.isArray(kept) ? kept : []
  if (all.length) {
    const needs = all.some((one) => Array.isArray(obj(one).secrets) && (obj(one).secrets as unknown[]).length > 0)
    let values: Obj = {}
    try {
      values = needs ? obj(JSON.parse((await read('mcp-servers')) ?? '{}')) : {}
    } catch {
      // Not readable: the person gives the secrets again.
    }
    const here = new Set((await engine.ask('listMcpServers', {})).servers.map(({ name }) => name.toLowerCase()))
    let missed = 0
    for (const one of all) {
      const found = connector(one, values)
      if (!found || here.has(found.server.name.toLowerCase())) continue
      try {
        await engine.ask('changeMcpServer', { change: { kind: 'add', server: found.server }, idempotencyKey: newIdempotencyKey() })
        if (!found.on) await engine.ask('changeMcpServer', { change: { kind: 'turn', name: found.server.name, on: false }, idempotencyKey: newIdempotencyKey() })
      } catch {
        // Its words can name an address, so they are not logged.
        missed++
      }
    }
    if (missed) log('warn', `connectors of the older app: ${missed} of ${all.length} could not be added`)
  }
  note({ connectors: true })
}
