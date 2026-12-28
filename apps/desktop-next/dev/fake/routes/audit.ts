import { Bytes, Refused, type Routes } from '../routes'

const ACTIONS = ['member.role_changed', 'key.created', 'org.budget_changed', 'policy.changed', 'team.created']
const events = Array.from({ length: 70 }, (_, i) => ({
  id: `evt_${i}`,
  at: new Date(Date.now() - i * 3_600_000 * 7).toISOString(),
  actor: { email: i % 2 ? 'ana@example.com' : 'sam@example.com', userId: i % 2 ? 'u_ana' : 'u_sam', kind: i % 3 ? 'ui' : 'api_key' },
  action: ACTIONS[i % ACTIONS.length]!,
  target: i % 5 === 0 ? { type: 'member', id: 'u_bo' } : i % 5 === 4 ? { type: 'team', id: 't_core', slug: 'core' } : { type: 'org', id: 'org_acme' },
  before: i % 5 === 0 ? { role: 'member', email: 'bo@example.com' } : i % 5 === 2 ? { limitUsd: 400 } : null,
  after: i % 5 === 0 ? { role: 'admin', email: 'bo@example.com' } : i % 5 === 2 ? { limitUsd: 500 } : null,
  surface: i % 3 ? 'ui' : 'cli',
  requestId: `req_${i}`,
  metadata: i % 5 === 2 ? { reason: 'quarter start' } : {},
}))
// Coding agent sessions, after the rest.
for (const [i, action] of ['agent_session.created', 'agent_session.stopped', 'agent_session.created'].entries())
  events.push({ ...events[0]!, id: `evt_session_${i}`, at: new Date(Date.now() - (i + 1) * 5 * 3_600_000).toISOString(), action, target: { type: 'agent_session', id: `cs_${i}` }, requestId: `req_session_${i}` })
const HOURS: Record<string, number> = { '24h': 24, '7d': 168, '30d': 720, '90d': 2160 }

/** Who filters by a whole email or user id, as Gateway matches it: a part of one finds nothing. */
function found(query: URLSearchParams) {
  const [since, action, actor, team] = ['since', 'action', 'actor', 'team'].map((key) => query.get(key))
  const limit = query.get('limit')
  if (limit && !(Number.isInteger(Number(limit)) && Number(limit) >= 1 && Number(limit) <= 500)) throw new Refused(400, 'invalid_request', 'limit must be a whole number from 1 to 500')
  if (since && !HOURS[since]) throw new Refused(400, 'invalid_request', 'since is 24h, 7d, 30d or 90d.')
  const areas = action?.split(',').map((pattern) => pattern.replace(/\*$/, ''))
  return events.filter(
    (e) => (!since || Date.now() - Date.parse(e.at) <= HOURS[since]! * 3_600_000) && (!areas || areas.some((a) => e.action.startsWith(a))) && (!actor || [e.actor.email, e.actor.userId].includes(actor.trim().toLowerCase())) && (!team || e.target.slug === team),
  )
}

export default {
  'GET /v1/audit': ({ query }) => {
    const all = found(query)
    const from = Number(query.get('cursor') ?? 0)
    return { scope: 'all', events: all.slice(from, from + 50), nextCursor: all.length > from + 50 ? String(from + 50) : null }
  },
  'GET /v1/audit/export.csv': ({ query }) =>
    new Bytes(Buffer.from(['at,actor,action', ...found(query).map((e) => `${e.at},${e.actor.email},${e.action}`)].join('\r\n') + '\r\n'), 'text/csv; charset=utf-8'),
} satisfies Routes
