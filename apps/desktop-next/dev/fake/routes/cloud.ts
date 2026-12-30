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
  cs_docs: { state: 'sleeping', stopReason: 'idle', sleepingSince: ago(35), nextRunAt: ago(-600) },
  cs_deploy: { state: 'ready', hostOnline: true, sleepAt: ago(-8) },
})
/** The machines of the sessions in the cloud, and one that a session of another device made. */
export const machines = (world: World) =>
  part<Machine[]>(world, 'machines', () => {
    const own = (world.cloud?.sessions ?? []).flatMap((session) => {
      const row = (session as unknown as { row?: { id: string; title: string } }).row ?? (session as unknown as { id: string; title: string })
      const how = some()[row.id]
      return how ? [{ id: `cm_${row.id}`, name: 'Cloud', sessionId: row.id, title: row.title, state: 'ready', ...how }] : []
    })
    return own.length ? [...own, { id: 'cm_other', name: 'Cloud', title: 'Check the release notes', state: 'ready', hostOnline: true }] : []
  })
const machine = (world: World, id: string) => {
  const found = machines(world).find((one) => one.id === id)
  if (!found) throw new Refused(404, 'machine_not_found', 'No such machine.')
  return found
}

export default {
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
