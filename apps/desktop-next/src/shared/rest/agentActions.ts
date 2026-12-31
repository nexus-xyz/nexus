import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { bool, obj, seg, str, strings } from './read'

// What agents may do in the app for the person (the action relay), and the requests of theirs that wait for a yes.

/** The actions that change stored state, in the order the page lists them. */
export const STATE_ACTIONS = ['session.archive', 'session.restore', 'session.pin', 'session.rename', 'session.snooze', 'session.stop', 'session.mark_read', 'project.archive', 'project.restore', 'project.pin'] as const
export type StateAction = (typeof STATE_ACTIONS)[number]
/** Whose sessions an agent may act on: the person's own, or their team's too. */
export type ActionScope = 'own' | 'team'
export interface Grant {
  state: StateAction[]
  /** Window actions: open a session, open Settings, fold projects. */
  window: boolean
  scope: ActionScope
}
/** Who asks: a bot's run, or a cloud session. */
export type Asker = 'bots' | 'cloudSessions'
export const ASKERS: readonly Asker[] = ['bots', 'cloudSessions']
export type Grants = Record<Asker, Grant> & {
  /** Nothing is set yet: these are the defaults. */
  default: boolean
  /** The person's own, capped by the organization. What runs. */
  effective: Record<Asker, Grant>
  /** The organization's ceiling. Null when Gateway sent none. */
  organization: Record<Asker, Grant> | null
}
export type GrantChange = Partial<Record<Asker, Partial<Grant>>>

export type ActionStatus = 'done' | 'queued' | 'awaiting_approval' | 'refused' | 'unknown'
export interface ActionRequest {
  id: string
  status: ActionStatus
  action: string
  targets: string[]
  actor: { kind: 'bot_run' | 'cloud_session' | 'unknown'; id: string; name: string }
  /** A refusal's code, such as `denied` or `expired`. */
  reason: string
  message: string
  createdAt: string
}

declare module './api' {
  interface RestApi {
    /** Null: this server has no action relay, or has it off. */
    'agentActions.grants': { params: void; result: Grants | null }
    'agentActions.setGrants': { params: { change: GrantChange }; result: Grants }
    'agentActions.request': { params: { id: string }; result: ActionRequest }
    'agentActions.approve': { params: { id: string }; result: ActionRequest }
    'agentActions.deny': { params: { id: string }; result: ActionRequest }
  }
}

const GRANTS = '/v1/policies/agent-actions'
const KNOWN = new Set<string>(STATE_ACTIONS)

export function readGrant(value: unknown): Grant {
  const g = obj(value)
  return { state: strings(g.state).filter((one): one is StateAction => KNOWN.has(one)), window: bool(g.window), scope: g.scope === 'team' ? 'team' : 'own' }
}
const both = (value: unknown): Record<Asker, Grant> => ({ bots: readGrant(obj(value).bots), cloudSessions: readGrant(obj(value).cloudSessions) })

export function readGrants(value: unknown): Grants {
  const a = obj(value)
  // Without `effective` nothing caps the person's own.
  const own = both(a)
  return { ...own, default: bool(a.default), effective: a.effective ? both(a.effective) : own, organization: a.organization ? both(a.organization) : null }
}

const STATUSES = new Set(['done', 'queued', 'awaiting_approval', 'refused'])
const KINDS = new Set(['bot_run', 'cloud_session'])
export function readRequest(value: unknown): ActionRequest {
  const a = obj(value)
  const actor = obj(a.actor)
  const status = str(a.status)
  const kind = str(actor.kind)
  return {
    id: str(a.id),
    status: STATUSES.has(status) ? (status as ActionStatus) : 'unknown',
    action: str(a.action),
    targets: strings(a.targets).length ? strings(a.targets) : strings(a.target),
    actor: { kind: KINDS.has(kind) ? (kind as 'bot_run' | 'cloud_session') : 'unknown', id: str(actor.id), name: str(actor.name) },
    reason: str(a.reason),
    message: str(a.message),
    createdAt: str(a.createdAt),
  }
}

/** A server without the relay says 404, one with it off 503. */
const absent = (error: unknown) => {
  if (error instanceof GatewayError && (error.status === 404 || error.status === 503)) return null
  throw error
}
const once = () => ({ 'Idempotency-Key': crypto.randomUUID() })

export default defineRest<'agentActions'>({
  'agentActions.grants': async (_params, rest) => {
    try {
      return readGrants(await rest.get(GRANTS))
    } catch (error) {
      return absent(error)
    }
  },
  'agentActions.setGrants': async ({ change }, rest) => readGrants(await rest.put(GRANTS, change)),
  'agentActions.request': async ({ id }, rest) => readRequest(await rest.get(`/v1/actions/${seg(id)}`)),
  'agentActions.approve': async ({ id }, rest) => readRequest(await rest.post(`/v1/actions/${seg(id)}/approve`, undefined, once())),
  'agentActions.deny': async ({ id }, rest) => readRequest(await rest.post(`/v1/actions/${seg(id)}/deny`, undefined, once())),
})
