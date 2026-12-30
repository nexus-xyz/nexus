import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import type { Connection } from '../connections'
import { wholeList } from '../connectorConsent'
import { chatPolicyOf, ruleOf, rulesOf, samePolicy, sameRule } from '../connectorRules'
import { bool, list, type Obj, obj, seg, str, strings } from '../read'

const connectionOf = (c: Obj): Connection => ({
  connector: str(c.connector),
  account: str(c.account),
  label: str(c.identity) || str(c.name) || str(c.account),
  scope: str(c.scope),
  // Gateway's word for one it does not trust to work may be new: only `active` works.
  status: bool(c.suspended) ? 'suspended' : c.status === 'active' ? 'active' : 'needs_reconnect',
})

/** Gateway refuses a save over a version that is no longer the last (412). Nothing is sent again by itself. */
const over = (what: string) => (error: unknown) => {
  throw error instanceof GatewayError && error.status === 412 ? new Error(what) : error
}
const RULE_MOVED = 'Someone else changed this. Review the current access, then change it again.'
const WRITES_MOVED = 'Someone else changed the write permissions. Close this and open it again.'

/** Gateway's refusals of a connector request that a person can act on, in the website's words. */
const REFUSED: Record<string, string> = {
  connector_available: 'It is already on for you. Refresh to connect it.',
  not_in_team: 'You can ask only for yourself, or for a team you are in.',
  connector_request_decided: 'Another admin already decided this request.',
  team_deleted: 'The team this request names was deleted. Decline it instead.',
}
const refusal = (error: unknown) => {
  const known = error instanceof GatewayError && REFUSED[error.code ?? '']
  throw known ? new Error(known, { cause: error }) : error
}

/** What Gateway says of a connector that it has no words for. What it can do is told from its actions. */
const NO_PURPOSE = /^.{1,60} can read it, and each write asks you first\.?$/

/** Only what a path is made of. */
const PATH = /^[MmLlHhVvCcSsQqTtAaZz\d\s,.eE+-]{1,20000}$/

export default defineRest<'connections'>({
  'connections.catalog': async (_p, rest) =>
    list(await rest.get('/v1/connectors'), 'connectors').flatMap((c) => {
      const id = str(c.name)
      const form = obj(c.form)
      const required = strings(form.required)
      const drawn = str(obj(c.icon).path)
      const label = (name: string) => name.replace(/_/g, ' ').replace(/^./, (first) => first.toUpperCase())
      return id
        ? [
            {
              id,
              name: str(c.displayName) || label(id.replace(/-/g, ' ')),
              purpose: NO_PURPOSE.test(str(c.purpose)) ? '' : str(c.purpose) || str(c.description),
              category: str(c.category),
              ...(PATH.test(drawn) && { drawn }),
              oauth: bool(c.oauth),
              offered: c.offered !== false,
              // Absent on an older Gateway: usable. `null`: it could not check.
              usable: c.usable === undefined || c.usable === true ? ('yes' as const) : c.usable === false ? ('no' as const) : ('unknown' as const),
              connects: strings(c.connects),
              about: [str(c.description), ...list(c.operations).flatMap((o) => [str(o.name), str(o.summary)])].join(' '),
              fields: Object.entries(obj(form.properties)).map(([name, value]) => {
                const field = obj(value)
                return { name, label: label(name), description: str(field.description), example: strings(field.examples)[0] ?? '', secret: field['x-nexus-secret'] === true, required: required.includes(name) }
              }),
            },
          ]
        : []
    }),
  // Only one connector's own page says which of its operations change something (`effect: mutate`).
  'connections.abilities': async ({ connector }, rest) => {
    const detail = obj(await rest.get(`/v1/connectors/${seg(connector)}`))
    if (str(detail.name) !== connector) throw new Error('Nexus answered about another connector.')
    const all = list(detail, 'operations').filter((o) => str(o.name))
    const effects = (id: string) => all.filter((o) => o.name === id).map((o) => o.effect)
    return all.map((o) => {
      const id = str(o.name)
      const said = effects(id)
      const kind = said.every((one) => one === 'read') ? 'read' : said.every((one) => one === 'mutate') ? 'change' : 'unknown'
      return { id, kind, changes: kind === 'change' && said.length === 1, title: str(o.title), full: str(o.summary) || id } as const
    })
  },
  'connections.requests': async (_p, rest) =>
    list(await rest.get('/v1/connector-requests'), 'requests').flatMap((r) => {
      const id = str(r.id)
      const state = r.state === 'approved' || r.state === 'declined' ? r.state : r.state === 'held' ? 'held' : null
      return id && state ? [{ id, state, connector: str(r.connector), team: str(r.team) || null, requestedBy: str(r.requestedBy), requestedAt: str(r.requestedAt), note: str(r.note), decidedBy: str(r.decidedBy), decidedAt: str(r.decidedAt) }] : []
    }),
  'connections.ask': async ({ connector, team, note }, rest) => void (await rest.post('/v1/connector-requests', { connector, ...(team && { team }), ...(note && { note }) }).catch(refusal)),
  'connections.decide': async ({ id, approve }, rest) => void (await rest.post(`/v1/connector-requests/${seg(id)}/${approve ? 'approve' : 'decline'}`, {}).catch(refusal)),
  'connections.list': async (_p, rest) => list(await rest.get('/v1/connections'), 'connections').map(connectionOf),
  'connections.verified': async (_p, rest) => wholeList(await rest.get('/v1/connections')).map(connectionOf),
  'connections.oauth': async ({ connector, scope, write, with: others }, rest) => {
    const ask = (more: object) => rest.post(`/v1/connections/${seg(connector)}/oauth`, { scope: scope ?? 'user', ...(write && { access: 'write' }), ...more })
    // An older Gateway takes one connector at a time, and says so with a 400 before anything starts.
    const answer = await (others?.length ? ask({ with: others }).catch((error: unknown) => (error instanceof GatewayError && error.status === 400 ? ask({}) : Promise.reject(error))) : ask({})).catch((error: unknown) => {
      throw error instanceof GatewayError && error.code === 'not_configured' ? new Error("It isn't available on this Nexus server yet.", { cause: error }) : error
    })
    return { url: str(obj(answer).authorizeUrl) }
  },
  'connections.connect': async ({ connector, fields, scope }, rest) => void (await rest.post(`/v1/connections/${seg(connector)}`, { ...fields, scope: scope ?? 'user' })),
  'connections.disconnect': async ({ connector, account, org }, rest) => void (await rest.delete(`/v1/connections/${seg(connector)}/${seg(account)}${org ? '?scope=org' : ''}`)),
  'connections.rules': async (_p, rest) => {
    const [rules, chat] = await Promise.all([rest.get('/v1/policies/connectors'), rest.get('/v1/policies/chat-writes').then(chatPolicyOf).catch(() => null)])
    return { connectors: rulesOf(rules), chat }
  },
  'connections.setRule': async ({ base, availability, teams }, rest) => {
    // An older Gateway sends no version, and a team that was deleted changes a rule but not its version: read it again.
    const now = rulesOf(await rest.get('/v1/policies/connectors')).find((r) => r.name === base.name)
    if (!now || !sameRule(now, base)) throw new Error(RULE_MOVED)
    const answer = await rest.put(`/v1/policies/connectors/${seg(base.name)}`, { availability, ...(teams.length && { teams }) }, base.version ? { 'if-match': `"${base.version}"` } : undefined).catch(over(RULE_MOVED))
    const saved = ruleOf(answer)
    if (!sameRule(saved, { ...base, availability, teams: [...teams].sort(), version: saved.version })) throw new Error("Nexus didn't confirm this change. Refresh to see who can use it now.")
  },
  'connections.agentWrites': async (_, rest) => {
    const [mine, org] = await Promise.all([
      rest.get('/v1/policies/agent-writes').catch((error: unknown) => {
        if (error instanceof GatewayError && error.status === 404) return null
        throw error
      }),
      rest.get('/v1/policies/chat-writes').catch(() => null),
    ])
    const enabled = obj(mine).enabled
    return typeof enabled === 'boolean' ? { enabled, waiting: obj(org).enabled === false } : null
  },
  'connections.setAgentWrites': async ({ enabled }, rest) => {
    const answer = await rest.put('/v1/policies/agent-writes', { enabled })
    if (obj(answer).enabled !== enabled) throw new Error("Nexus didn't confirm this change. Refresh to check your settings.")
  },
  'connections.setChatWrites': async ({ base, enabled = base.enabled, writes }, rest) => {
    // The read brings the version that the save then goes over (shared/etag.ts).
    if (!samePolicy(chatPolicyOf(await rest.get('/v1/policies/chat-writes')), base)) throw new Error(WRITES_MOVED)
    const answer = await rest.put('/v1/policies/chat-writes', { enabled, ...(writes && { operations: writes }) }).catch(over(WRITES_MOVED))
    if (!samePolicy(chatPolicyOf(answer), { enabled, writes: writes ?? base.writes })) throw new Error("Nexus didn't confirm this change. Refresh to see what is allowed now.")
  },
})
