import type { World } from '../world'
import { START } from '../data'
import { portProblem } from '../../../src/shared/rest/cloud'
import { part, Refused, type Routes } from '../routes'

type Values = Record<string, unknown> & { keeps?: Record<string, boolean> }
type Machine = Record<string, unknown> & { id: string; state: string }

const KEEPS = ['commands', 'previews', 'browser', 'mcp', 'subagents', 'agentRequests']
const DEFAULTS = { sleepAfterMinutes: 30, answerWaitMinutes: 60, keeps: Object.fromEntries(KEEPS.map((keep) => [keep, true])), taskHoldMinutes: 240, machineHoldMinutes: 720 }
/** The lowest and highest that each value may be. */
const RANGE: Record<string, [number, number]> = { sleepAfterMinutes: [1, 240], answerWaitMinutes: [0, 1440], taskHoldMinutes: [1, 1440], machineHoldMinutes: [1, 1440] }

const values = (world: World) => part<Values>(world, 'awake', () => ({}))
const awake = (own: Values) => ({ ...DEFAULTS, sleepAfterMinutes: null, ...own, keeps: { ...DEFAULTS.keeps, ...own.keeps }, defaults: DEFAULTS, limits: { sleepAfterMaxMinutes: 240, machineHoldMaxMinutes: 1440 } })

function change(own: Values, body: Values) {
  const wrong = () => new Refused(400, 'invalid_keep_awake', 'A value is out of range.')
  for (const [key, value] of Object.entries(body)) {
    if (key === 'keeps') {
      if (Object.entries(body.keeps ?? {}).some(([keep, on]) => !KEEPS.includes(keep) || typeof on !== 'boolean')) throw wrong()
    } else if (!(key === 'sleepAfterMinutes' && value === null)) {
      const [low, high] = RANGE[key] ?? [1, 0]
      if (!Number.isInteger(value) || (value as number) < low || (value as number) > high) throw wrong()
    }
  }
  return Object.assign(own, body, { keeps: { ...own.keeps, ...body.keeps } })
}

/** By the fake's clock, which is not this computer's. */
const BORN = Date.now()
const ago = (minutes: number) => new Date(START + Date.now() - BORN - minutes * 60_000).toISOString()
const some = (): Record<string, Partial<Machine>> => ({
  cs_docs: { state: 'sleeping', stopReason: 'idle', sleepingSince: ago(35), nextRunAt: ago(-600), restorableUntil: ago(-7 * 24 * 60) },
  cs_deploy: { state: 'ready', hostOnline: true, sleepAt: ago(-8) },
})
/** The machines of the sessions in the cloud, and one that a session of another device made. */
export const machines = (world: World) =>
  part<Machine[]>(world, 'machines', () => {
    const own = (world.cloud?.sessions ?? []).flatMap((session) => {
      const row = (session as unknown as { row?: { id: string; title: string } }).row ?? (session as unknown as { id: string; title: string })
      const how = some()[row.id]
      return how ? [{ id: `cm_${row.id}`, name: 'Cloud', sessionId: row.id, title: row.title, state: 'ready', sessionState: 'live', sessionArchivedAt: null, restorableUntil: null, ...how }] : []
    })
    return own.length ? [...own, { id: 'cm_other', name: 'Cloud', title: 'Check the release notes', state: 'ready', hostOnline: true, sessionState: 'live', sessionArchivedAt: null, restorableUntil: null }] : []
  })
const machine = (world: World, id: string) => {
  const found = machines(world).find((one) => one.id === id)
  if (!found) throw new Refused(404, 'machine_not_found', 'No such machine.')
  return found
}

/** `largeLocked` in a world: a plan without the large size. `noSizes`: a server from before the sizes. */
const SIZES = [
  { id: 'small', cpus: 2, memoryGb: 4, hours: 0.5, allowed: true },
  { id: 'default', cpus: 4, memoryGb: 8, hours: 1, allowed: true },
  { id: 'large', cpus: 8, memoryGb: 16, hours: 2, allowed: true },
]
const picked = (world: World) => part<{ size: string }>(world, 'machineSize', () => ({ size: 'auto' }))
const RAN = [3 * 60 + 24, 12 * 60 + 5, 38]
const machineSettings = (world: World) => {
  const own = machines(world).map(({ id }, at) => ({ id, size: at === 1 ? 'large' : 'default', ranMs: (RAN[at] ?? 90) * 60_000 }))
  const { largeLocked, noSizes } = (world.rest ?? {}) as { largeLocked?: boolean; noSizes?: boolean }
  if (noSizes) throw new Refused(404, 'not_found', 'no such endpoint')
  return { size: picked(world).size, sizes: SIZES.map((one) => (one.id === 'large' && largeLocked ? { ...one, allowed: false } : one)), machines: own, ranMs: own.reduce((sum, one) => sum + one.ranMs, 25 * 60 * 60_000), since: ago(60 * 24 * 20) }
}

export default {
  'GET /v1/cloud/machine-settings': ({ world }) => machineSettings(world),
  'PUT /v1/cloud/machine-settings': ({ world, body }) => {
    machineSettings(world)
    const { size } = (body ?? {}) as { size?: string }
    if (size !== 'auto' && !SIZES.some((one) => one.id === size)) throw new Refused(400, 'invalid_machine_size', 'No such size.')
    picked(world).size = size!
    return machineSettings(world)
  },
  'GET /v1/cloud/keep-awake': ({ world }) => awake(values(world)),
  'PUT /v1/cloud/keep-awake': ({ world, body }) => awake(change(values(world), (body ?? {}) as Values)),
  'GET /v1/cloud/machines': ({ world }) => ({ machines: machines(world) }),
  'POST /v1/cloud/prepared-machines': () => ({}),
  // A wake takes a moment, as a real one does.
  'POST /v1/cloud/machines/:id/wake': ({ world, params }) => {
    const one = machine(world, params.id!)
    // Gateway refuses a wake while the disk is still being saved.
    if (one.state === 'stopping') {
      setTimeout(() => Object.assign(one, { state: 'sleeping' }), 3_000)
      throw new Refused(503, 'cloud_machine_stopping', 'This machine is still going to sleep; it can wake once its disk is saved. Try again in a moment')
    }
    if (one.state !== 'sleeping') return one
    Object.assign(one, { state: 'starting', stopReason: undefined, sleepingSince: undefined })
    setTimeout(() => Object.assign(one, { state: 'ready', hostOnline: true }), 6_000)
    return one
  },
  'POST /v1/cloud/machines/:id/sleep': ({ world, params }) => {
    const one = machine(world, params.id!)
    if (one.state !== 'ready') throw new Refused(409, 'machine_not_ready', 'The machine is not awake.')
    return Object.assign(one, { state: 'sleeping', hostOnline: false, sleepAt: undefined, sleepingSince: ago(0) })
  },
  'DELETE /v1/cloud/machines/:id': ({ world, params }) => {
    const all = machines(world)
    all.splice(all.indexOf(machine(world, params.id!)), 1)
    return {}
  },
  // A clone copies a sleeping machine into a new session; the copy takes a moment, as a real one does.
  'POST /v1/cloud/machines/:id/clone': ({ world, params, body }) => {
    const one = machine(world, params.id!)
    if (one.state === 'gone') throw new Refused(410, 'cloud_machine_gone', "This machine's disk expired.")
    if (one.state !== 'sleeping') throw new Refused(409, 'cloud_machine_running', 'Only a sleeping machine can be cloned. Put it to sleep first.')
    const all = machines(world)
    const session = `cs_clone${all.length}`
    const { title } = (body ?? {}) as { title?: string }
    const copy: Machine = { id: `cm_${session}`, name: 'Cloud', sessionId: session, title: title ?? one.title, state: 'creating', sessionState: 'live', sessionArchivedAt: null, restorableUntil: null }
    all.unshift(copy)
    setTimeout(() => Object.assign(copy, { state: 'ready', hostOnline: true }), 6_000)
    return { sessionId: session, machine: copy }
  },
  'POST /v1/cloud/machines/:id/links': ({ world, params, body }) => {
    const one = machine(world, params.id!)
    const { kind, port } = body as { kind?: string; port?: number }
    if (kind === 'desktop') return { url: `https://watch.boat.example/${one.id}`, expiresAt: ago(-60) }
    if (kind !== 'port' || portProblem(port ?? 0)) throw new Refused(400, 'invalid_port', portProblem(port ?? 0) || 'kind is port (with a port) or desktop')
    return { url: `https://${port}--${one.id}.boat.example/?token=t` }
  },
  'GET /v1/cloud/sessions/:id/files': ({ params }) => ({
    sessionId: params.id,
    enabled: true,
    files: [
      { id: 'f_report', path: 'outputs/report.pdf', size: 482_113, contentType: 'application/pdf', createdAt: ago(20) },
      { id: 'f_data', path: 'outputs/tables/sales.csv', size: 1_204, contentType: 'text/csv', createdAt: ago(90) },
    ],
  }),
  'GET /v1/cloud/sessions/:id/files/:file': ({ params }) => ({ id: params.file, url: `https://files.nexus.example/${params.file}`, expiresAt: ago(-10) }),
} satisfies Routes
