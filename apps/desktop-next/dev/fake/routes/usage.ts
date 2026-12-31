import { Bytes, part, Refused, type Routes } from '../routes'
import type { World } from '../world'

const budget = () => ({ usd: 500 as number | null, person: 100 as number | null, own: {} as Record<string, number | null>, managers: [] as string[] })
// `begun`: the calls that started this month, which a limit counts. The rest began last month and was recorded in this one.
const people = [
  { userId: 'u_sam', name: 'Sam Example', spentUsd: 214.5, begun: 209.2 },
  { userId: 'u_ana', name: 'Ana Lima', spentUsd: 48.1, begun: 46.4 },
  { userId: 'u_kim', name: 'Kim Park', spentUsd: 99.2, begun: 91.6 },
]
const isMember = (world: World) => (world.rest?.org as { id?: string } | undefined)?.id === 'org_beta'
const read = (body: unknown) => {
  const b = body as { monthlyUsdDecimal?: string }
  return b.monthlyUsdDecimal ? Number(b.monthlyUsdDecimal) : null
}
const GROUPS: Record<string, string[]> = { team: ['Platform', 'Core', 'No team'], person: ['Sam Example', 'Ana Lima', 'Kim Park'], model: ['claude-opus-5-6', 'claude-sonnet-5-6', 'gpt-5-codex', 'boat/standard'], provider: ['Anthropic', 'OpenAI', 'Own servers'], product: ['Chat', 'Code', 'API'], key: ['CI (nxs_4f2a)', 'Laptop (nxs_91bc)', 'No key'] }

/** Gateway's own list: another is refused. */
const GROUP_BYS = ['team', 'person', 'model', 'provider', 'product', 'key', 'day', 'hour']
const refuseGroup = (by: string | null) => {
  if (by && !GROUP_BYS.includes(by)) throw new Refused(400, 'invalid_request', `groupBy must be one of: ${GROUP_BYS.join(', ')}`)
  return {}
}
const call = (n: number) => ({
  id: `call_${n}`,
  // Newest first, as Gateway lists them.
  at: `2026-12-23T${23 - n}:00:00Z`,
  status: n % 6 === 2 ? 'failed' : n % 6 === 4 ? 'refused' : 'settled',
  ...(n % 6 === 2 && { reason: 'The provider answered 529: overloaded.' }),
  ...(n % 6 === 4 && { overspendLevel: 'person', reason: 'person limit reached', overspendLimitUsd: '100.000000', overspendAmountUsd: '0.100000', overspendOverUsd: '0.062000', overspendPeriod: 'month' }),
  model: 'claude-opus-5-6',
  provider: 'anthropic',
  product: 'agents',
  teamId: n % 3 ? 'team_platform' : null,
  userId: people[n % 3]!.userId,
  agentSessionId: n % 2 ? 'cs_search' : 'cs_login',
  chatSessionId: n % 6 === 3 ? 'cs_login' : null,
  inputTokens: 1200 * ((n % 6) + 1),
  outputTokens: 300,
  costUsd: n % 6 === 4 ? '0.000000' : '0.042',
  reservedUsd: '0.100000',
  fundedBy: n % 6 === 1 ? 'nexus_credit' : 'own_key',
})

export default {
  'GET /v1/spend': ({ world }) => {
    // As Gateway answers a member: what is left for them, and nothing of the organization's budget.
    if (isMember(world)) return { resetsAt: '2027-01-01T00:00:00Z', remainingUsd: 41.8, budgetPeriod: 'month', ...(world.rest?.pay as object) }
    const b = part(world, 'budget', budget)
    return { resetsAt: '2027-01-01T00:00:00Z', budgetUsd: b.usd, periodSpentUsd: 401.8, reservedUsd: 3.2, remainingUsd: (b.usd ?? 0) - 401.8, budgetPeriod: world.rest?.budgetPeriod ?? 'month', ...(world.rest?.pay as object) }
  },
  'GET /v1/analytics/usage': ({ query }) => {
    // The teams under Platform.
    if (query.get('under') === 'Platform') return { under: { id: 't_platform', slug: 'Platform', name: 'Platform', level: 'team', path: [{ id: 't_eng', slug: 'engineering', name: 'Engineering' }] }, totals: { spentUsd: 250, calls: 3000, callsByStatus: { failed: 24 } }, groups: [{ key: 'Infra', slug: 'infra', label: 'Infra', level: 'team', calls: 2000, spentUsd: 180, share: 0.72, callsByStatus: { failed: 20 }, errorRate: 0.01 }, { key: 'Platform', label: 'Platform', direct: true, calls: 1000, spentUsd: 70, share: 0.28, callsByStatus: { failed: 4 }, errorRate: 0.004 }], series: ['2026-12-20', '2026-12-21', '2026-12-22'].map((date, i) => ({ date, calls: 900, spentUsd: 80 + i * 5, groups: { Infra: 60 + i * 5, Platform: 20 } })) }
    // Held to cloud machines' spend: the report names the product.
    if (query.get('product') === 'cloud/compute') {
      const team = query.get('groupBy') === 'team'
      const of = (key: string, label: string, spentUsd: number) => ({ key, label, calls: 0, spentUsd, share: spentUsd / 86.4 })
      return { product: 'cloud/compute', totals: { spentUsd: 86.4, calls: 0, callsByStatus: {} }, groups: team ? [of('Platform', 'Platform', 61.2), of('unassigned', 'No team', 25.2)] : [of('u_ana', 'Ana Lima', 48.1), of('u_sam', 'Sam Example', 31.3), of('unassigned', 'Unassigned', 7)], series: Array.from({ length: 6 }, (_, i) => ({ date: `2026-12-${18 + i}`, spentUsd: 8 + ((i * 5) % 13) })).filter((d) => d.date >= (query.get('from') ?? '') && d.date <= (query.get('to') ?? '9')) }
    }
    // A range that ended before today is the one the figures compare against: less was spent in it.
    const past = (query.get('to') ?? '9') < new Date().toISOString().slice(0, 10)
    const k = past ? 0.8 : 1
    // A model's group is keyed by its catalog id, and each day says what each model cost.
    const modelKey = (label: string) => label.startsWith('boat/') ? label : `${label.startsWith('gpt') ? 'openai' : 'anthropic'}/${label}`
    const byModel = (query.get('groupBy') ?? 'model') === 'model'
    const labels = GROUPS[query.get('groupBy') ?? 'model'] ?? []
    const keyOf = (label: string) => (label === 'No team' ? 'unassigned' : byModel ? modelKey(label) : label)
    const shares = labels.length > 3 ? [0.56, 0.25, 0.1, 0.09] : [0.62, 0.28, 0.1]
    const report = {
    ...refuseGroup(query.get('groupBy')),
    totals: { spentUsd: 401.8 * k, calls: Math.round(5210 * k), inputTokens: 8_200_000, outputTokens: 1_100_000, callsByStatus: { failed: 12, refused: 3 }, overspendPrevented: { calls: 3, amountUsd: 4.2 * k, amountUsdDecimal: (4.2 * k).toFixed(6) } },
    groups: labels.map((label, i) => ({ key: keyOf(label), label, calls: Math.round(5210 * k * shares[i]!), spentUsd: 401.8 * k * shares[i]! * (past && i === 0 ? 0.6 : 1), share: shares[i], inputTokens: Math.round(8_200_000 * shares[i]!), outputTokens: Math.round(1_100_000 * shares[i]!), callsByStatus: { failed: i === 0 ? 9 : 1 }, errorRate: i === 0 ? 0.0042 : 0.001, ...(query.get('groupBy') === 'team' && label !== 'No team' && { level: i ? 'department' : 'team', hasChildren: true }), ...(label === 'Core' && { deleted: true }), ...(label.startsWith('Laptop') && { revoked: true }) })),
    // One day of each of the two months before, so that they are offered.
    series: [...['2026-10-12', '2026-11-05'].map((date) => ({ date, spentUsd: 120 })), ...Array.from({ length: 14 }, (_, i) => ({ date: `2026-12-${String(i + 10).padStart(2, '0')}`, spentUsd: 10 + ((i * 7) % 30) }))].filter((d) => d.date >= (query.get('from') ?? '') && d.date <= (query.get('to') ?? '9'))
      .map((d) => ({ ...d, calls: Math.round(d.spentUsd * 13), groups: Object.fromEntries(labels.map((label, i) => [keyOf(label), d.spentUsd * shares[i]!])) })),
    // One team's people, keyed by who they are.
    ...(query.get('team') && { groups: people.map((p, i) => ({ key: p.userId, errorRate: 0.002, label: p.name, spentUsd: p.spentUsd, calls: 900 - i * 250, share: [0.53, 0.22, 0.25][i] ?? 0 })) }),
    }
    return report
  },
  'GET /v1/analytics/usage/export.csv': ({ query }) => {
    refuseGroup(query.get('groupBy'))
    return new Bytes(Buffer.from('key,calls,spentUsd\n'), 'text/csv; charset=utf-8')
  },
  'GET /v1/spend/calls/export.csv': () => new Bytes(Buffer.from('id,at,status,costUsd\ncall_0,2026-12-23T10:00:00Z,settled,0.042\n'), 'text/csv; charset=utf-8'),
  // The first file stops at the row limit, and its last line says what asks for the rest.
  'GET /v1/spend/calls/export.jsonl': ({ query }) => new Bytes(Buffer.from(`{"id":"call_0"}\n${JSON.stringify({ manifest: { family: 'spend_calls', format: 'jsonl', rows: 1, range: { from: query.get('from'), to: query.get('to') }, complete: !!query.get('cursor'), nextCursor: query.get('cursor') ? null : 'part2' } })}\n`), 'application/x-ndjson; charset=utf-8'),
  'GET /v1/analytics/usage/export.jsonl': () => new Bytes(Buffer.from('{"key":"a"}\n'), 'application/x-ndjson; charset=utf-8'),
  'GET /v1/agents/sessions/export.csv': () => new Bytes(Buffer.from('id,agent\ncs_login,claude\n'), 'text/csv; charset=utf-8'),
  'GET /v1/agents/sessions/export.jsonl': () => new Bytes(Buffer.from('{"id":"cs_login"}\n'), 'application/x-ndjson; charset=utf-8'),
  'GET /v1/spend/calls': ({ world, query }) => {
    if (isMember(world)) throw new Refused(403, 'role_required', "only the org's owner or admins can list the organization's spend calls (spend.read_all)")
    const is = (name: string, value: string) => !query.get(name) || query.get(name) === value
    const all = Array.from({ length: 12 }, (_, i) => call(i)).filter((c) => is('status', c.status) && (!query.get('model') || query.get('model')!.endsWith(c.model)) && is('person', c.userId) && is('product', c.product) && is('session', c.agentSessionId) && (!query.get('from') || c.at.slice(0, 10) >= query.get('from')!) && (!query.get('to') || c.at.slice(0, 10) <= query.get('to')!))
    const next = query.get('cursor') ? undefined : 'next'
    return { calls: query.get('cursor') ? all.slice(6) : all.slice(0, 6), nextCursor: all.length > 6 ? next : undefined }
  },
  'GET /v1/spend/calls/:id': ({ params }) => {
    const n = Number(/^call_(\d+)$/.exec(params.id!)?.[1] ?? 99)
    if (n > 11) throw new Refused(404, 'not_found', 'unknown call')
    return call(n)
  },
  'GET /v1/budgets': ({ world }) => {
    const b = part(world, 'budget', budget)
    if (isMember(world)) return { canManage: false, canGrant: false, scope: 'own', personDefault: null, people: [{ userId: people[0]!.userId, name: people[0]!.name, spentUsd: 58.2, spentByRecordDateUsd: '58.200000', budgetUsedUsd: '58.200000', limitUsd: b.person, atLimit: false, reservedUsd: 0, source: 'default', role: 'member', limitManager: false }] }
    return {
      canManage: true,
      canGrant: true,
      scope: 'org',
      personDefault: b.person === null ? null : { monthlyUsd: b.person },
      people: people.map(({ begun, ...p }) => {
        const limit = p.userId in b.own ? b.own[p.userId] : b.person
        return { ...p, limitUsd: limit, email: `${p.userId.slice(2)}@acme.example`, spentByRecordDateUsd: p.spentUsd.toFixed(6), budgetUsedUsd: limit == null ? null : begun.toFixed(6), remainingUsd: limit == null ? null : Math.max(0, limit - begun), atLimit: limit != null && begun >= limit, reservedUsd: 0, source: p.userId in b.own ? 'own' : limit === null ? 'none' : 'default', role: p.userId === 'u_ana' ? 'admin' : 'member', limitManager: b.managers.includes(p.userId) }
      }),
    }
  },
  'POST /v1/orgs/budget': ({ world, body }) => {
    const { budgetUsdDecimal: usd, period } = body as { budgetUsdDecimal: string | null; period?: string }
    if (period) world.rest = { ...world.rest, budgetPeriod: period }
    part(world, 'budget', budget).usd = usd === null ? null : Number(usd)
  },
  'PUT /v1/budgets/person-default': ({ world, body }) => void (part(world, 'budget', budget).person = read(body)),
  'GET /v1/people/:id/budget': ({ world, params }) => {
    const b = part(world, 'budget', budget)
    return { monthlyUsd: b.own[params.id!] ?? b.person }
  },
  'PUT /v1/people/:id/budget': ({ world, params, body }) => {
    const b = part(world, 'budget', budget)
    const usd = read(body)
    if (usd === null) delete b.own[params.id!]
    else b.own[params.id!] = usd
  },
  'PUT /v1/budgets/limit-managers/:id': ({ world, params }) => void part(world, 'budget', budget).managers.push(params.id!),
  'DELETE /v1/budgets/limit-managers/:id': ({ world, params }) => {
    const b = part(world, 'budget', budget)
    b.managers = b.managers.filter((one) => one !== params.id)
  },
} satisfies Routes
