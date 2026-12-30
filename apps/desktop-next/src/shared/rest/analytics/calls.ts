import { GatewayError } from '../../gateway'
import type { AgentRun, ArtifactUsage, ExportedFile, PlanFigures, PullRequestFigures, SessionCounts, SessionDay, UsageDay } from '../analytics'
import { defineRest, type Rest } from '../api'
import { list, num, type Obj, obj, query, str } from '../read'

/** An older Gateway has no such address, or has another call under it. */
const orNone = (error: unknown) => {
  if (error instanceof GatewayError && (error.status === 404 || (error.status === 405 && error.code === 'method_not_allowed'))) return null
  throw error
}
const days = (all: unknown, name: string): UsageDay[] => list(all).map((d) => ({ date: str(d.day), count: num(d[name]) ?? null }))
const counts = (o: Obj): SessionCounts => ({ started: num(o.started) ?? 0, succeeded: num(o.succeeded) ?? 0, failed: num(o.failed) ?? 0, interrupted: num(o.interrupted) ?? 0, lost: num(o.lost) ?? 0, success: num(o.successRate) ?? null, medianMs: num(o.medianDurationMs) ?? null })
const byKey = (o: Obj) => list(o.groups).map((g) => ({ key: str(g.key), ...counts(g) }))

const pulls = (o: Obj): PullRequestFigures => ({ opened: num(o.pullRequests) ?? null, measured: num(o.measured) ?? null, merged: num(o.merged) ?? null, added: num(o.linesAdded) ?? null, removed: num(o.linesRemoved) ?? null })

/** What went in is new input and what the cache held. */
function plan(o: Obj): PlanFigures {
  const parts = [o.inputTokens, o.cacheReadTokens, o.cacheCreationTokens].map(num).filter((n) => n !== undefined)
  return { calls: num(o.calls) ?? 0, inputTokens: parts.length ? parts.reduce((a, b) => a + b, 0) : null, outputTokens: num(o.outputTokens) ?? null, estimateUsd: num(o.estimatedCostUsdDecimal) ?? null, unpriced: num(o.unpricedCalls) ?? 0 }
}

/** A figure's exact decimal twin when Gateway sends it. */
const money = (o: Obj, name: string) => num(o[`${name}Decimal`]) ?? num(o[name]) ?? null

function run(o: Obj): AgentRun {
  const spend = obj(o.spend)
  const usage = obj(o.usage)
  const gateway = str(o.via) === 'nexus'
  const inputs = [usage.inputTokens, usage.cacheReadTokens, usage.cacheCreationTokens].map(num).filter((n) => n !== undefined)
  // A call with no price has no part in the estimate. All without one: there is none.
  const priced = (num(usage.calls) ?? 0) > (num(usage.unpricedCalls) ?? 0)
  return {
    id: str(o.id),
    agent: str(o.agent),
    model: str(o.model),
    via: str(o.via),
    access: str(o.access),
    person: str(o.person),
    userId: str(o.userId),
    team: str(o.team),
    cwd: str(o.cwd),
    agentSessionId: str(o.agentSessionId),
    status: str(o.status),
    exitCode: num(o.exitCode) ?? null,
    startedAt: str(o.startedAt),
    durationMs: num(o.durationMs) ?? null,
    calls: num(gateway ? spend.calls : usage.calls) ?? null,
    costUsd: gateway ? money(spend, 'usd') : null,
    inputTokens: inputs.length ? inputs.reduce((a, b) => a + b, 0) : null,
    outputTokens: num(usage.outputTokens) ?? null,
    estimateUsd: priced ? money(usage, 'estimatedCostUsd') : null,
  }
}

/** The first counted day, when that is after the first day asked for. */
const since = (day: unknown, from: string) => (str(day) > from ? str(day) : '')

const ended = (d: Obj): SessionDay['ended'] => {
  const [succeeded, failed, interrupted, lost] = [d.succeeded, d.failed, d.interrupted, d.lost].map(num)
  return succeeded === undefined || failed === undefined || interrupted === undefined || lost === undefined ? null : { succeeded, failed, interrupted, lost }
}

const viewsOf = (all: unknown): ArtifactUsage['views'] =>
  list(all).map((d) => {
    const [member, external, open] = [d.member, d.external, d.public].map(num)
    return { date: str(d.day), by: member === undefined || external === undefined || open === undefined ? null : { member, external, public: open } }
  })

/** The most rows Gateway puts in one file. */
const FILE_ROWS = 100_000
const FAMILIES = { 'analytics/usage': 'usage', 'spend/calls': 'spend_calls', 'agents/sessions': 'agent_sessions' }

function lines(text: string) {
  let n = 0
  for (let at = text.indexOf('\n'); at !== -1; at = text.indexOf('\n', at + 1)) n++
  return n
}
function lastLine(text: string): Obj {
  const whole = text.trimEnd()
  try {
    return obj(JSON.parse(whole.slice(whole.lastIndexOf('\n') + 1)))
  } catch {
    return {}
  }
}

/** Whether the file holds everything: JSON Lines say it in their last line, a CSV file on its line in the audit log. */
async function fileOf(text: string, what: keyof typeof FAMILIES, csv: boolean, rest: Rest): Promise<ExportedFile> {
  // The log is read only for a file with that many lines: fewer prove it whole.
  if (csv && lines(text) <= FILE_ROWS) return { text }
  let manifest: Obj
  if (csv) {
    const log = await rest.get(`/v1/audit${query({ action: 'observability.exported', since: '1h', limit: 10 })}`).catch(() => null)
    // Newest first: this file's own line, or another person's of the same minute, whose cursor Gateway refuses.
    manifest = list(obj(log).events)
      .map((e) => obj(obj(e.metadata).manifest))
      .find((m) => m.family === FAMILIES[what] && m.format === 'csv') ?? {}
  } else manifest = obj(lastLine(text).manifest)
  if (manifest.complete === true) return { text }
  if (!str(manifest.nextCursor)) return { text, unsure: true }
  // With its own days: they are part of what the cursor is for.
  const range = obj(manifest.range)
  return { text, next: { cursor: str(manifest.nextCursor), ...(str(range.from) && { from: str(range.from), to: str(range.to) }) } }
}

export default defineRest<'analytics'>({
  'analytics.export': async ({ what, format = 'csv', ...params }, rest) => {
    // Each written out: dev/site reads the paths from here.
    const jsonl = format === 'jsonl'
    const path =
      what === 'spend/calls' ? (jsonl ? '/v1/spend/calls/export.jsonl' : '/v1/spend/calls/export.csv') : what === 'agents/sessions' ? (jsonl ? '/v1/agents/sessions/export.jsonl' : '/v1/agents/sessions/export.csv') : jsonl ? '/v1/analytics/usage/export.jsonl' : '/v1/analytics/usage/export.csv'
    return fileOf(await rest.get<string>(`${path}${query(params)}`), what, !jsonl, rest)
  },
  'analytics.exportsPassed': async (_p, rest) => {
    // A day that is none: Gateway refuses it and writes no file. 404: the website does not pass the call on.
    try {
      await rest.get('/v1/agents/sessions/export.jsonl?from=x')
    } catch (error) {
      return !(error instanceof GatewayError && (error.status === 404 || error.status === 0))
    }
    return true
  },
  'analytics.runs': async (params, rest) => {
    const a = obj(await rest.get(`/v1/agents/sessions${query({ limit: 50, ...params })}`))
    const t = a.totals === undefined ? null : obj(a.totals)
    return {
      runs: list(a.sessions).map(run),
      nextCursor: str(a.nextCursor),
      totals: t && { calls: num(t.calls) ?? 0, costUsd: num(t.costUsd) ?? null, planSessions: num(t.planSessions) ?? 0, planReported: num(t.planReported) ?? 0, planEstimateUsd: num(t.planEstimatedUsd) ?? null },
    }
  },
  'analytics.agents': async (span, rest) => {
    const read = (groupBy: string) => rest.get(`/v1/analytics/agents/sessions${query({ ...span, groupBy })}`).then(obj)
    const answers = await Promise.all([read('agent'), read('via')]).catch(orNone)
    if (!answers) return null
    const [agents, routes] = answers
    const totals = obj(agents.totals)
    return { ...counts(totals), own: agents.scope !== 'org', people: num(totals.people) ?? null, since: since(agents.measuredFrom, span.from), days: list(agents.series).map((d) => ({ date: str(d.day), count: num(d.started) ?? null, ended: ended(d) })), agents: byKey(agents), routes: byKey(routes) }
  },
  'analytics.people': async (span, rest) => {
    // Counts only: `people=false` leaves the names and emails out.
    const answer = await rest.get(`/v1/analytics/agents${query({ ...span, people: false })}`).catch(orNone)
    if (!answer) return null
    const all = list(obj(answer).days)
    // An older Gateway answers the days without the count.
    if (!all.length || all.some((d) => num(d.engineers) === undefined)) return null
    return {
      own: obj(answer).scope !== 'org',
      days: all.map((d) => ({ date: str(d.day), people: num(d.engineers)!, nexus: num(d.gatewayEngineers) ?? null, ownPlan: num(d.subscriptionEngineers) ?? null, products: Object.fromEntries(list(d.products).map((p) => [str(p.product), num(p.engineers) ?? 0])) })),
    }
  },
  'analytics.ownPlans': async (span, rest) => {
    const answer = await rest.get(`/v1/analytics/agents/subscription${query({ ...span, groupBy: 'agent' })}`).catch(orNone)
    if (!answer) return null
    const a = obj(answer)
    return { ...plan(obj(a.totals)), agents: list(a.groups).map((g) => ({ key: str(g.key), ...plan(g) })) }
  },
  'analytics.pullRequests': async (span, rest) => {
    const answer = await rest.get(`/v1/analytics/agents/pull-requests${query({ ...span, groupBy: 'agent' })}`).catch(orNone)
    if (!answer) return null
    const a = obj(answer)
    return { ...pulls(obj(a.totals)), agents: list(a.groups).map((g) => ({ key: str(g.key), ...pulls(g) })) }
  },
  'analytics.cloud': async (span, rest) => {
    const answer = await rest.get(`/v1/analytics/cloud${query({ ...span, groupBy: 'person' })}`).catch(orNone)
    if (!answer) return null
    const a = obj(answer)
    const totals = obj(a.totals)
    const allowance = obj(a.allowance)
    const used = num(allowance.usedHours)
    const included = num(allowance.includedHours)
    return {
      sessions: num(totals.sessionsStarted) ?? null,
      hours: num(totals.machineHours) ?? null,
      planHours: num(totals.planHours) ?? null,
      since: since(a.hoursMeasuredFrom, span.from),
      days: days(a.series, 'machineHours'),
      people: list(a.groups).map((g) => ({ userId: str(g.userId), sessions: num(g.sessionsStarted) ?? 0, hours: num(g.machineHours) ?? 0, planHours: num(g.planHours) ?? 0 })),
      plan: a.allowanceStatus === 'included' && used !== undefined && included !== undefined ? { used, included, resetsAt: str(allowance.resetAt) } : a.allowanceStatus === 'unavailable' ? 'unavailable' : null,
    }
  },
  'analytics.artifacts': async (span, rest) => {
    const answer = await rest.get(`/v1/analytics/artifacts${query({ ...span })}`).catch(orNone)
    if (!answer) return null
    const a = obj(answer)
    const audiences = list(a.byAudience).map((one) => ({ key: str(one.audience), count: num(one.count) ?? 0 }))
    const outside = obj(a.external)
    return {
      shared: Array.isArray(a.byAudience) ? audiences.reduce((sum, one) => sum + one.count, 0) : null,
      pages: num(obj(a.published).pages) ?? null,
      opens: num(outside.opens) ?? null,
      requests: num(outside.requests) ?? null,
      chats: num(obj(a.published).chats) ?? null,
      sessions: num(obj(a.published).sessions) ?? null,
      readers: num(outside.readers) ?? null,
      reports: num(outside.reports) ?? null,
      audiences,
      authors: list(a.topAuthors).map((one) => ({ userId: str(one.userId), count: num(one.count) ?? 0 })),
      days: days(a.series, 'published'),
      made: num(obj(a.pages).created) === undefined ? null : { pages: num(obj(a.pages).created)!, versions: num(obj(a.pages).versionsWritten) ?? 0 },
      views: viewsOf(obj(a.views).series),
    }
  },
})
