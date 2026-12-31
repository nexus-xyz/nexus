import { STATE_ACTIONS } from '../../../src/shared/rest/agentActions'
import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'

// What agents may do in the app (the action relay), and their requests. Only where the world's Gateway has the
// `actionRelay` feature. `world.rest.agentActions` is what a world starts with.

type Grant = { state: string[]; window: boolean; scope: 'own' | 'team' }
type Both = { bots: Grant; cloudSessions: Grant }
export interface FakeRequest {
  id: string
  status: 'done' | 'queued' | 'awaiting_approval' | 'refused'
  action: string
  targets: string[]
  actor: { kind: 'bot_run' | 'cloud_session'; id: string; name: string }
  createdAt: string
  reason?: string
  message?: string
  /** Where its targets are: on this computer the engine still has to run it. */
  local?: boolean
}
export interface FakeAgentActions {
  /** The person's own. Absent: the defaults. */
  own?: Both
  organization?: Both
  requests?: FakeRequest[]
}

const DEFAULT = ['session.archive', 'session.pin', 'session.rename', 'session.snooze', 'session.stop', 'session.mark_read']
const fresh = (): Grant => ({ state: [...DEFAULT], window: false, scope: 'own' })
const everything = (): Grant => ({ state: [...STATE_ACTIONS], window: true, scope: 'team' })
const cap = (own: Grant, org: Grant): Grant => ({ state: own.state.filter((one) => org.state.includes(one)), window: own.window && org.window, scope: own.scope === 'team' && org.scope === 'team' ? 'team' : 'own' })

function of(world: World) {
  if ((world.rest?.features as { actionRelay?: boolean } | undefined)?.actionRelay !== true) throw new Refused(404, 'not_found', 'No such route.')
  return part<FakeAgentActions>(world, 'agentActions', () => ({}))
}
const org = (state: FakeAgentActions): Both => state.organization ?? { bots: everything(), cloudSessions: everything() }

function answer(state: FakeAgentActions) {
  const own = state.own ?? { bots: fresh(), cloudSessions: fresh() }
  const ceiling = org(state)
  return { ...own, default: !state.own, effective: { bots: cap(own.bots, ceiling.bots), cloudSessions: cap(own.cloudSessions, ceiling.cloudSessions) }, organization: ceiling }
}

function changed(was: Grant, body: unknown): Grant {
  if (body === undefined) return was
  const change = body as Partial<Grant>
  const unknown = (change.state ?? []).filter((one) => !(STATE_ACTIONS as readonly string[]).includes(one))
  if (unknown.length) throw new Refused(400, 'invalid_setting', `Unknown action: ${unknown.join(', ')}`)
  return { state: change.state ?? was.state, window: change.window ?? was.window, scope: change.scope === 'team' || change.scope === 'own' ? change.scope : was.scope }
}

function request(world: World, id: string) {
  const found = (of(world).requests ?? []).find((one) => one.id === id)
  if (!found) throw new Refused(404, 'not_found', 'No such request.')
  return found
}
const waiting = (one: FakeRequest) => {
  if (one.status !== 'awaiting_approval') throw new Refused(409, 'not_waiting', 'This request was answered already.')
  return one
}
const shown = ({ local: _local, ...one }: FakeRequest) => one

export default {
  'GET /v1/policies/agent-actions': ({ world, query }) => (query.get('scope') === 'org' ? org(of(world)) : answer(of(world))),
  'PUT /v1/policies/agent-actions': ({ world, body }) => {
    const state = of(world)
    const now = answer(state)
    const change = (body ?? {}) as Partial<Record<'bots' | 'cloudSessions', unknown>>
    state.own = { bots: changed(now.bots, change.bots), cloudSessions: changed(now.cloudSessions, change.cloudSessions) }
    return answer(state)
  },
  'GET /v1/actions/:id': ({ world, params }) => shown(request(world, params.id!)),
  'POST /v1/actions/:id/approve': ({ world, params }) => {
    const one = waiting(request(world, params.id!))
    one.status = one.local ? 'queued' : 'done'
    return shown(one)
  },
  'POST /v1/actions/:id/deny': ({ world, params }) => {
    const one = waiting(request(world, params.id!))
    Object.assign(one, { status: 'refused', reason: 'denied', message: 'You denied it.' })
    return shown(one)
  },
} satisfies Routes
