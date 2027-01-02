import { GatewayError } from '../gateway'
import { optionalMillis } from '../view-models/time'
import { defineRest } from './api'
import { bool, list, num, obj, seg, str } from './read'

// Cloud machines, as crates/nexus-client/src/cloud_keep_awake.rs and nexus-cloud's gateway.rs read them.

/** Work that may keep a machine awake, each with its switch. */
export const KEEPS = ['commands', 'previews', 'browser', 'mcp', 'subagents', 'agentRequests'] as const
export type Keep = (typeof KEEPS)[number]

export interface AwakeValues {
  /** Null: the organization's default. */
  sleepAfterMinutes: number | null
  /** 0 is off. */
  answerWaitMinutes: number
  keeps: Record<Keep, boolean>
  taskHoldMinutes: number
  machineHoldMinutes: number
}
export interface CloudAwake extends AwakeValues {
  orgSleepMinutes: number | null
  sleepMaxMinutes: number
  holdMaxMinutes: number
}
/** Only what changes. `keeps` merges key by key. */
export type AwakeChange = Partial<Omit<AwakeValues, 'keeps'>> & { keeps?: Partial<Record<Keep, boolean>> }

export interface CloudMachine {
  id: string
  name: string
  /** The session it is for. Empty on a machine from before sessions had their own. */
  session: string
  title: string
  /** `queued`, `creating`, `starting`, `ready`, `stopping`, `sleeping`, `failed`, `gone`… */
  state: string
  error: string
  /** `idle`, `budget`, `max_run`, `not_enabled` or `resize`, while it is stopped. */
  stopReason: string
  /** Whether the app can reach its host now. Undefined: Gateway does not say. */
  online?: boolean
  sleepAt?: number
  sleepingSince?: number
  queuedUntil?: number
  nextRunAt?: number
  /** The steps of its start so far, in order; the last one may still run. Only from the watch, as the next two. */
  start?: { kind: string; from: number; to?: number }[]
  /** The person keeps it awake. No `until`: until its session is archived. Null: they do not. Undefined: this server takes no hold. */
  hold?: { until?: number } | null
  /** What runs on it. While it sleeps: what still ran, and why that did not keep it awake. */
  work?: { kind: string; label: string; ignored?: string }[]
  /** False: the same again cannot work after this failure. */
  retry?: boolean
  /** Why it failed, for the app, and the step of its start where it did. Only from the watch. */
  failure?: { code?: string; step?: string }
  /** What became of its session: `live`, `archived`, `deleted` or `none`. Undefined: this Gateway does not say. */
  sessionState?: string
  /** When its session was archived. */
  sessionArchivedAt?: number
  /** Until when Gateway keeps the disk of a sleeping machine. */
  restorableUntil?: number
}

/** A size that machines come in. */
export interface MachineSize {
  id: string
  cpus: number
  memoryGb: number
  /** How many of the plan's hours an hour of it takes. */
  hours: number
  /** Whether the organization's plan has it. */
  allowed: boolean
}
export interface MachineSettings {
  /** `auto`, or the id of one of `sizes`. */
  size: string
  /** Smallest first. */
  sizes: MachineSize[]
  machines: { id: string; size: string; ranMs: number }[]
  /** How long all of the person's machines ran this month, the deleted ones too. */
  ranMs: number
}

/** A file the agent saved in ~/outputs, which Nexus keeps. */
export interface SavedFile {
  id: string
  path: string
  size: number
  at?: number
}

/** The ports the provider keeps for itself: Gateway refuses a link to them. */
export const portProblem = (port: number) =>
  !Number.isInteger(port) || port < 1 || port > 65535 || [22, 6080, 8090, 8911].includes(port) || (port >= 47984 && port <= 48010) ? 'A port from 1 to 65535, and not 22, 6080, 8090, 8911 or 47984 to 48010.' : ''

declare module './api' {
  interface RestApi {
    /** A web address for what listens on `port` of the machine, or for watching its screen. */
    'cloud.link': { params: { machine: string; port?: number }; result: { url: string } }
    /** Null: this Gateway keeps no files. */
    'cloud.files': { params: { session: string }; result: SavedFile[] | null }
    'cloud.file': { params: { session: string; file: string }; result: { url: string } }
    /** Null: this Gateway keeps no settings. */
    'cloud.awake': { params: void; result: CloudAwake | null }
    'cloud.setAwake': { params: AwakeChange; result: CloudAwake }
    /** Null: this Gateway knows no sizes. */
    'cloud.machineSettings': { params: void; result: MachineSettings | null }
    'cloud.setMachineSize': { params: { size: string }; result: MachineSettings }
    /** Null: cloud machines are off, or not for this person. */
    'cloud.machines': { params: void; result: CloudMachine[] | null }
    'cloud.wake': { params: { machine: string }; result: void }
    'cloud.sleep': { params: { machine: string }; result: void }
    /** The machine and its disk, for good. One that Gateway no longer has counts as deleted. */
    'cloud.delete': { params: { machine: string }; result: void }
    /** A copy of a sleeping machine, in a new session. Its machine is `queued` or `creating` for a few minutes. */
    'cloud.clone': { params: { machine: string; title?: string }; result: { session: string; machine: CloudMachine } }
  }
}

const AWAKE = '/v1/cloud/keep-awake'
const MACHINES = '/v1/cloud/machines'
const SETTINGS = '/v1/cloud/machine-settings'

const keepsOf = (value: unknown) => Object.fromEntries(KEEPS.map((keep) => [keep, obj(value)[keep] !== false])) as Record<Keep, boolean>

export function readAwake(answer: unknown): CloudAwake {
  const a = obj(answer)
  const defaults = obj(a.defaults)
  const limits = obj(a.limits)
  const value = (key: string, or: number) => num(a[key]) ?? num(defaults[key]) ?? or
  return {
    sleepAfterMinutes: num(a.sleepAfterMinutes) ?? null,
    answerWaitMinutes: value('answerWaitMinutes', 60),
    keeps: keepsOf(a.keeps),
    taskHoldMinutes: value('taskHoldMinutes', 240),
    machineHoldMinutes: value('machineHoldMinutes', 720),
    orgSleepMinutes: num(defaults.sleepAfterMinutes) ?? null,
    sleepMaxMinutes: num(limits.sleepAfterMaxMinutes) ?? 240,
    holdMaxMinutes: num(limits.machineHoldMaxMinutes) ?? 1440,
  }
}

export const readMachineSettings = (answer: unknown): MachineSettings => ({
  size: str(obj(answer).size) || 'auto',
  sizes: list(answer, 'sizes').flatMap((s) => (str(s.id) ? { id: str(s.id), cpus: num(s.cpus) ?? 0, memoryGb: num(s.memoryGb) ?? 0, hours: num(s.hours) ?? 1, allowed: s.allowed !== false } : [])),
  machines: list(answer, 'machines').flatMap((m) => (str(m.id) ? { id: str(m.id), size: str(m.size), ranMs: num(m.ranMs) ?? 0 } : [])),
  ranMs: num(obj(answer).ranMs) ?? 0,
})

const time = (value: unknown) => (typeof value === 'number' ? value : typeof value === 'string' ? optionalMillis(value) : undefined)

/** One machine as Gateway sends it. Undefined: it has no id. */
export function readMachine(value: unknown): CloudMachine | undefined {
  const m = obj(value)
  if (!str(m.id)) return undefined
  return {
    id: str(m.id),
    name: str(m.name).trim(),
    session: str(m.sessionId),
    title: str(m.title).trim(),
    state: str(m.state) || 'starting',
    error: str(m.error),
    stopReason: str(m.stopReason),
    online: 'hostOnline' in m ? bool(m.hostOnline) : undefined,
    sleepAt: time(m.sleepAt),
    sleepingSince: time(m.sleepingSince),
    queuedUntil: time(m.queuedUntil),
    nextRunAt: time(m.nextRunAt),
    sessionState: str(m.sessionState) || undefined,
    sessionArchivedAt: time(m.sessionArchivedAt),
    restorableUntil: time(m.restorableUntil),
  }
}

/** Without those that Gateway runs a bot on (`managedBy`): a person has nothing to do with them, and no session there. */
export const readMachines = (answer: unknown): CloudMachine[] => list(answer, 'machines').flatMap((m) => (m.managedBy ? [] : (readMachine(m) ?? [])))

/** Gateway's refusals of a clone, in words. */
const CLONE_REFUSALS: Record<string, string> = {
  cloud_machine_running: 'Only a sleeping machine can be cloned. Put it to sleep first.',
  cloud_machine_gone: "This machine's disk expired, so it can't be cloned.",
  cloud_clone_unsupported: "This machine's cloud provider can't clone machines.",
}

/** The new session and its machine, `queued` or `creating` while the copy is made. */
export async function cloneMachine(ask: () => Promise<unknown>): Promise<{ session: string; machine: CloudMachine }> {
  let answer: unknown
  try {
    answer = await ask()
  } catch (error) {
    if (!(error instanceof GatewayError)) throw error
    const words = CLONE_REFUSALS[error.code ?? ''] ?? (error.status === 410 ? CLONE_REFUSALS.cloud_machine_gone : error.status === 405 ? "This Gateway can't clone machines yet." : undefined)
    if (words) throw new Error(words, { cause: error })
    throw error
  }
  const machine = readMachine(obj(answer).machine)
  if (!machine) throw new Error("Gateway didn't say which machine the clone runs on.")
  return { session: str(obj(answer).sessionId) || machine.session, machine }
}

/** What `read` gives, or null when Gateway refuses with one of these. */
const unless = async <T>(statuses: number[], read: Promise<T>): Promise<T | null> => {
  try {
    return await read
  } catch (error) {
    if (error instanceof GatewayError && statuses.includes(error.status)) return null
    throw error
  }
}

/** A machine still going to sleep cannot wake yet (Gateway's 503 `cloud_machine_stopping`): asked again until it can, for `patience` ms. */
export async function wake(ask: () => Promise<unknown>, patience = 60_000, every = 2_000): Promise<void> {
  const until = Date.now() + patience
  for (;;) {
    try {
      return void (await ask())
    } catch (error) {
      if (!(error instanceof GatewayError) || error.code !== 'cloud_machine_stopping') throw error
      if (Date.now() >= until) throw new Error("The machine is still going to sleep, so it can't wake yet. Try again in a few minutes.", { cause: error })
      await new Promise((next) => setTimeout(next, every))
    }
  }
}

export default defineRest<'cloud'>({
  'cloud.awake': (_p, rest) => unless([404, 405], rest.get(AWAKE).then(readAwake)),
  'cloud.setAwake': async (change, rest) => {
    try {
      return readAwake(await rest.put(AWAKE, change))
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'invalid_keep_awake') throw new Error("That value isn't available now. Choose another.", { cause: error })
      throw error
    }
  },
  'cloud.machineSettings': (_p, rest) => unless([403, 404, 405], rest.get(SETTINGS).then(readMachineSettings)),
  'cloud.setMachineSize': async (change, rest) => readMachineSettings(await rest.put(SETTINGS, change)),
  'cloud.machines': (_p, rest) => unless([403, 404, 405, 503], rest.get(MACHINES).then(readMachines)),
  'cloud.wake': ({ machine }, rest) => wake(() => rest.post(`${MACHINES}/${seg(machine)}/wake`, {})),
  'cloud.sleep': async ({ machine }, rest) => void (await rest.post(`${MACHINES}/${seg(machine)}/sleep`, {})),
  'cloud.delete': async ({ machine }, rest) => void (await unless([404], rest.delete(`${MACHINES}/${seg(machine)}`))),
  'cloud.clone': ({ machine, title }, rest) => cloneMachine(() => rest.post(`${MACHINES}/${seg(machine)}/clone`, title === undefined ? {} : { title })),
  'cloud.link': async ({ machine, port }, rest) => ({ url: str(obj(await rest.post(`${MACHINES}/${seg(machine)}/links`, port === undefined ? { kind: 'desktop' } : { kind: 'port', port })).url) }),
  'cloud.files': ({ session }, rest) =>
    unless(
      [404, 503],
      rest.get(`/v1/cloud/sessions/${seg(session)}/files`).then((answer) => {
        const a = obj(answer)
        return a.enabled === false ? [] : list(a.files).flatMap((f) => (str(f.id) ? { id: str(f.id), path: str(f.path), size: num(f.size) ?? 0, at: time(f.createdAt) } : []))
      }),
    ),
  'cloud.file': async ({ session, file }, rest) => ({ url: str(obj(await rest.get(`/v1/cloud/sessions/${seg(session)}/files/${seg(file)}`)).url) }),
})
