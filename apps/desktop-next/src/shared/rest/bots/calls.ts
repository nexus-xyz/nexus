import { GatewayError } from '../../gateway'
import { optionalMillis } from '../../view-models/time'
import { defineRest, type Rest } from '../api'
import type { Bot, Conversation, Named, NewBotProposal, Proposal, Run, RunEvent, RunSteps, Schedule, SetupChange, SetupPreview, Trigger, Turn } from '../bots'
import { bool, list, num, obj, query, seg, str, strings } from '../read'

// Bots, as crates/nexus-client/src/{bots,bot_sessions,bot_triggers,bot_work,connector_reads}.rs names the routes and
// reads them: a thing without an id is left out, and a word this app does not know is `unknown`.

const oneOf = <T extends string>(value: unknown, ...words: readonly T[]): T | 'unknown' => words.find((word) => word === value) ?? 'unknown'

const BOTS = '/v1/bots'
const one = (bot: string) => `${BOTS}/${seg(bot)}`
const words = (value: unknown) => str(value) || undefined
const at = (value: unknown) => optionalMillis(words(value))
/** The most events of one read. */
const EVENTS = 500
const MOST_PAGES = 20

export function readBot(answer: unknown): Bot | null {
  const b = obj(answer)
  if (!str(b.id)) return null
  return {
    id: str(b.id),
    nexus: b.kind === 'nexus',
    name: str(b.name),
    job: str(b.job),
    greeting: words(b.greeting),
    avatar: str(b.avatar),
    owner: oneOf(b.ownerKind, 'person', 'company'),
    agent: str(b.agent),
    model: words(b.model),
    effort: words(b.effort),
    fast: bool(b.fast),
    pays: b.pays === undefined || b.pays === null ? undefined : oneOf(b.pays, 'plan', 'credits', 'api_key'),
    runsOn: oneOf(b.runsOn, 'cloud', 'byoc', 'local'),
    projects: strings(b.projects),
    audience: words(b.audience) === undefined ? undefined : oneOf(b.audience, 'projects', 'private'),
    trust: oneOf(b.trust, 'never', 'ask_first', 'replies', 'trusted'),
    runsPerHour: num(obj(b.limits).runsPerHour),
    paused: bool(b.paused),
    pausedReason: oneOf(b.pausedReason, 'owner', 'admin', 'quota', 'kill_switch', 'owner_left', 'source_removed'),
  }
}

/** The most of what came with an event. */
const FIELDS = 8
const plain = (value: unknown) => (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' ? String(value) : '')

function readTurn(t: Record<string, unknown>): Turn {
  const members = list(t.members)
  const events = members.map(({ event }) => obj(event)).filter((event) => Object.keys(event).length)
  const [first, newest] = [obj(events[0]), obj(events.at(-1))]
  const kind = oneOf(t.kind, 'message', 'run_now', 'event', 'worker_end', 'bot_message')
  const worker = obj(t.worker)
  return {
    kind,
    state: oneOf(t.state, 'queued', 'leased', 'sending', 'accepted', 'stopping', 'done', 'failed', 'stopped', 'stopped_uncertain', 'cancelled', 'failed_before_accept'),
    session: words(t.sessionId),
    generation: num(t.generation) ?? 0,
    start: num(t.startEvent),
    end: num(t.endEvent),
    quiet: bool(t.quiet),
    quietReason: words(t.quietReason),
    source: str(first.source) || { run_now: 'manual', bot_message: 'bot', worker_end: 'worker', message: '', event: '', unknown: '' }[kind],
    event: words(newest.kind),
    title: words(newest.title),
    fields: Object.entries(obj(newest.payload))
      .flatMap(([name, value]): [string, string][] => (plain(value) ? [[name, plain(value)]] : []))
      .slice(0, FIELDS),
    merged: Math.max(1, members.length),
    posted: list(t.posted).flatMap(({ target }) => str(target) || []),
    skipped: bool(t.skipped),
    group: words(t.group),
    worker: str(worker.sessionId) ? { session: str(worker.sessionId), from: str(worker.originRun), title: words(worker.title) } : undefined,
  }
}

function readConversation(answer: unknown): Conversation | undefined {
  const c = obj(answer)
  return Object.keys(c).length ? { session: words(c.sessionId), generation: num(c.generation) ?? 0, needsSignIn: bool(c.needsSignIn) } : undefined
}

export function readRun(answer: unknown): Run | null {
  const r = obj(answer)
  if (!str(r.id)) return null
  const reason = obj(r.reason)
  const turn = obj(r.turn)
  // Not a turn: the conversation could not take it.
  const alone = turn.state === 'per_run'
  return {
    id: str(r.id),
    trigger: words(r.triggerId),
    status: oneOf(r.status, 'queued', 'running', 'done', 'failed', 'needs_decision', 'cancelled', 'expired'),
    attempt: num(r.attempt) ?? 0,
    readOnly: bool(r.readOnly),
    spendMicros: num(r.spendMicros) ?? 0,
    outcome: words(r.outcomeLine),
    queuedAt: at(r.queuedAt),
    startedAt: at(r.startedAt),
    endedAt: at(r.endedAt),
    source: words(r.source) === undefined ? undefined : oneOf(r.source, 'time', 'github', 'slack', 'linear', 'webhook', 'mention', 'chat', 'bot', 'manual'),
    message: words(r.message),
    chat: words(r.botSessionId),
    sessions: list(r.sessions).flatMap((s) => (str(s.id) ? [{ id: str(s.id), role: oneOf(s.role, 'run', 'worker'), attempt: num(s.attempt) }] : [])),
    reason: str(reason.code)
      ? {
          code: oneOf(reason.code, 'waiting_for_computer', 'no_plan', 'plan_unsupported', 'plan_used_up', 'budget_limit', 'cloud_unavailable', 'start_failed', 'delivery_uncertain', 'history_off'),
          until: num(reason.untilMs),
          level: words(reason.level),
          limitMicros: num(reason.limitMicros),
          errorCode: words(reason.errorCode),
        }
      : undefined,
    turn: Object.keys(turn).length && !alone ? readTurn(turn) : undefined,
    alone: alone ? oneOf(turn.legacyReason, 'image', 'start_failed', 'generation_churn') : undefined,
  }
}
const runsOf = (answer: unknown) => list(answer, 'runs').flatMap((raw) => readRun(raw) ?? [])

export function readTrigger(answer: unknown): Trigger | null {
  const t = obj(answer)
  if (!str(t.id)) return null
  const schedule = obj(t.schedule)
  return {
    id: str(t.id),
    kind: oneOf(t.kind, 'time', 'github', 'slack', 'linear', 'manual', 'webhook', 'mention'),
    prompt: str(t.prompt),
    schedule: Object.keys(schedule).length ? { everySeconds: num(schedule.everySeconds), cron: words(schedule.cron), timezone: str(schedule.timezone) } : undefined,
    filter: t.filter && Object.keys(obj(t.filter)).length ? obj(t.filter) : undefined,
    notify: words(t.notify),
    reportTo: words(t.reportTo),
    maxRunsPerDay: num(t.maxRunsPerDay),
    overlap: words(t.overlap),
    catchUp: words(t.catchUp),
    allowedSenders: strings(t.allowedSenders),
    enabled: bool(t.enabled),
    nextRunAt: at(t.nextRunAt),
  }
}

const CHANGES = ['instructions', 'projects', 'addTriggers', 'removeTriggers', 'connect']
const ASKED = ['kind', 'prompt', 'schedule', 'filter']
/** A trigger that is not there yet has no id. Its place in the list is one. */
const askedTriggers = (raw: unknown) => list(raw).flatMap((one, i) => readTrigger({ enabled: true, ...one, id: `new${i}` }) ?? [])

/** A time in epoch ms. An ISO time is read too. */
const millis = (value: unknown) => (typeof value === 'number' ? num(value) : at(value))
const MOST_RUNS = 3

/** Undefined: no preview, or one this app can't read. */
export function readPreview(answer: unknown): SetupPreview | undefined {
  const p = obj(answer)
  if (!Array.isArray(p.triggers)) return undefined
  return {
    triggers: list(p.triggers).flatMap((t) => {
      const index = num(t.index)
      if (index === undefined) return []
      return [
        {
          index,
          kind: str(t.kind),
          nextRuns: (Array.isArray(t.nextRuns) ? t.nextRuns : []).flatMap((run) => millis(run) ?? []).slice(0, MOST_RUNS),
          events: list(t.events).flatMap((e) => {
            const when = millis(e.at)
            return when === undefined ? [] : [{ at: when, summary: str(e.summary) }]
          }),
          reason: words(t.reason) === undefined ? undefined : oneOf(t.reason, 'no_recent_events', 'events_not_kept'),
        },
      ]
    }),
  }
}

export function readProposal(answer: unknown): Proposal | null {
  const p = obj(answer)
  const change = obj(p.change)
  if (!str(p.id)) return null
  const asked = list(change.addTriggers)
  return {
    id: str(p.id),
    run: str(p.runId),
    state: oneOf(p.state, 'open', 'accepted', 'replaced', 'applied', 'undone', 'rejected'),
    outdated: bool(p.outdated),
    change: {
      instructions: words(change.instructions),
      projects: change.projects === undefined ? undefined : strings(change.projects),
      add: askedTriggers(asked),
      remove: strings(change.removeTriggers),
      connect: strings(change.connect),
      more: Object.keys(change).some((key) => !CHANGES.includes(key)) || asked.some((raw) => Object.keys(raw).some((key) => !ASKED.includes(key))),
    },
    preview: readPreview(p.preview),
    undoUntil: millis(p.undoUntil),
    createdAt: millis(p.createdAt),
    settledAt: millis(p.settledAt),
  }
}
const proposalsOf = (answer: unknown) => list(obj(answer).proposals).flatMap((raw) => readProposal(raw) ?? [])

/** An empty zone is left out: the person's own. */
const wireSchedule = ({ everySeconds, cron, timezone }: Schedule) => ({ ...(everySeconds !== undefined && { everySeconds }), ...(cron && { cron }), ...(timezone && { timezone }) })
/** A change as Gateway takes it: what the reader made of it, back. */
export const wireChange = ({ instructions, projects, add, remove, connect }: SetupChange) => ({
  ...(instructions !== undefined && { instructions }),
  ...(projects && { projects }),
  ...(add.length && { addTriggers: add.map(({ kind, prompt, schedule, filter }) => ({ kind, prompt, ...(schedule && { schedule: wireSchedule(schedule) }), ...(filter && { filter }) })) }),
  ...(remove.length && { removeTriggers: remove }),
  ...(connect.length && { connect }),
})

export function readNewBot(answer: unknown): NewBotProposal | null {
  const n = obj(answer)
  if (!str(n.id)) return null
  return {
    id: str(n.id),
    // Not in every Gateway's answer: without them the proposal shows on the Nexus page.
    from: words(n.fromBotId),
    run: words(n.runId),
    state: oneOf(n.state, 'open', 'accepted', 'replaced', 'rejected'),
    name: str(n.name),
    job: str(n.job),
    projects: strings(n.projects),
    triggers: askedTriggers(n.triggers),
    createdAt: millis(n.createdAt),
    settledAt: millis(n.settledAt),
    bot: words(n.botId),
  }
}

const had = (bot: Bot | null): Bot => {
  if (!bot) throw new GatewayError("Couldn't load the bot. Try again.", 502, null, null)
  return bot
}
const refused = (error: unknown) => error instanceof GatewayError && error.status >= 403 && error.status <= 405

function readEvent(raw: Record<string, unknown>): RunEvent[] {
  const [seq, time] = [num(raw.seq), num(raw.at)]
  if (seq === undefined) return []
  if (typeof raw.body !== 'string') return [{ seq, at: time ?? 0, body: null }]
  try {
    return [{ seq, at: time ?? 0, body: obj(JSON.parse(raw.body)) }]
  } catch {
    return []
  }
}

async function steps({ session, after }: { session: string; after: number }, rest: Rest): Promise<RunSteps> {
  try {
    const found = obj(await rest.get(`/v1/sessions/${seg(session)}`))
    const [machine, thread] = [str(obj(found.machine).id), str(found.threadId)]
    if (!machine || !thread) return { kind: 'starting' }
    // Reading it never wakes the machine.
    const page = obj(await rest.get(`/v1/cloud/machines/${seg(machine)}/history/${seg(thread)}/events${query({ after, limit: EVENTS })}`))
    if (page.enabled !== true) return { kind: 'closed', why: 'history_off' }
    const raw = list(page.events)
    return { kind: 'read', events: raw.flatMap(readEvent), more: raw.length >= EVENTS }
  } catch (error) {
    if (refused(error)) return { kind: 'closed', why: 'refused' }
    throw error
  }
}

/** Another write holds the bot for a moment (409 `bot_busy`): asked again twice. Each try has a key of its own, because
 *  Gateway keeps what it answered to a key, a refusal too. */
export async function skip(ask: () => Promise<unknown>, wait = 300) {
  for (let tries = 1; ; tries++) {
    try {
      return void (await ask())
    } catch (error) {
      if (!(error instanceof GatewayError) || error.status !== 409) throw error
      if (error.code !== 'bot_busy') throw new GatewayError("It already started, so it wasn't skipped.", 409, error.code, null)
      if (tries >= 3) throw new GatewayError("The bot was busy, so these weren't skipped. Try again.", 409, error.code, null)
      await new Promise((next) => setTimeout(next, wait))
    }
  }
}

/** Every page of what a connector sees. It stops at a page that points at itself. */
async function everyPage(read: (after: string | undefined) => Promise<{ found: Named[]; next: string }>): Promise<Named[]> {
  const all = new Map<string, Named>()
  let after: string | undefined
  for (let page = 0; page < MOST_PAGES; page++) {
    const { found, next } = await read(after)
    for (const item of found) all.set(item.id, item)
    if (!next || next === after) break
    after = next
  }
  return [...all.values()].sort((a, b) => a.name.localeCompare(b.name))
}

export default defineRest<'bots'>({
  'bots.org': async (_, rest) => {
    let answer: unknown
    try {
      answer = await rest.get('/v1/orgs/bots')
    } catch (error) {
      // Bots are off there, or the server has no such view.
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
    return list(obj(answer).bots).map((b) => ({
      id: str(b.id),
      name: str(b.name),
      createdBy: str(b.createdBy),
      spentUsd: (num(b.spendWindowMicros) ?? 0) / 1e6,
      spentTotalUsd: (num(b.spendTotalMicros) ?? 0) / 1e6,
      lastRunAt: words(b.lastRunAt),
      idle: bool(b.idle),
      idleSince: words(b.idleSince),
    }))
  },
  'bots.list': async (_p, rest) => list(await rest.get(BOTS), 'bots').flatMap((raw) => readBot(raw) ?? []),
  'bots.get': async ({ bot }, rest) => {
    try {
      return readBot(await rest.get(one(bot)))
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
  },
  'bots.create': async ({ owner, projects, runsOn = 'cloud', ...bot }, rest) =>
    had(readBot(await rest.post(BOTS, { ...bot, ownerKind: owner, runsOn, ...(projects.length ? { projects } : {}) }, { 'Idempotency-Key': crypto.randomUUID() }))),
  'bots.change': async ({ bot, change }, rest) => had(readBot(await rest.patch(one(bot), change))),
  'bots.pause': async ({ bot, paused }, rest) => had(readBot(await rest.post(`${one(bot)}/${paused ? 'pause' : 'resume'}`, undefined, { 'Idempotency-Key': crypto.randomUUID() }))),
  'bots.run': async ({ bot, key }, rest) => void (await rest.post(`${one(bot)}/runs`, {}, { 'Idempotency-Key': key })),
  'bots.delete': async ({ bot }, rest) => {
    try {
      await rest.delete(one(bot))
    } catch (error) {
      if (!(error instanceof GatewayError && error.status === 404)) throw error
    }
  },
  'bots.runs': async ({ bot, limit, before }, rest) => {
    const answer = obj(await rest.get(`${one(bot)}/runs${query({ limit, before })}`))
    return { runs: runsOf(answer), next: words(answer.nextBefore), cursor: 'nextBefore' in answer }
  },
  'bots.openChat': async ({ bot }, rest) => {
    const id = str(obj(await rest.post(`${one(bot)}/sessions`, {}, { 'Idempotency-Key': crypto.randomUUID() })).id)
    if (!id) throw new GatewayError("Couldn't load the chat. Try again.", 502, null, null)
    return id
  },
  'bots.chat': async ({ bot, chat }, rest) => {
    const answer = obj(await rest.get(`${one(bot)}/sessions/${seg(chat)}`))
    return { runs: runsOf(answer), conversation: readConversation(obj(answer.session).conversation) }
  },
  'bots.fresh': async ({ bot, chat }, rest) => void (await rest.post(`${one(bot)}/sessions/${seg(chat)}/fresh`, undefined, { 'Idempotency-Key': crypto.randomUUID() })),
  'bots.send': async ({ bot, chat, text, key }, rest) => readRun(await rest.post(`${one(bot)}/sessions/${seg(chat)}/messages`, { text }, { 'Idempotency-Key': key })),
  'bots.takeBack': async ({ bot, run }, rest) => void (await rest.post(`${one(bot)}/runs/${seg(run)}/cancel`, undefined, { 'Idempotency-Key': crypto.randomUUID() })),
  'bots.steps': steps,
  'bots.stop': async ({ session }, rest) => void (await rest.post(`/v1/sessions/${seg(session)}/stop`, undefined, { 'Idempotency-Key': crypto.randomUUID() })),
  'bots.stopTurn': async ({ bot, run }, rest) => void (await rest.post(`${one(bot)}/runs/${seg(run)}/stop`, undefined, { 'Idempotency-Key': crypto.randomUUID() })),
  'bots.skip': ({ bot, run }, rest) => skip(() => rest.post(`${one(bot)}/runs/${seg(run)}/skip`, undefined, { 'Idempotency-Key': crypto.randomUUID() })),
  'bots.triggers': async ({ bot }, rest) => list(await rest.get(`${one(bot)}/triggers`), 'triggers').flatMap((raw) => readTrigger(raw) ?? []),
  'bots.addTrigger': async ({ bot, trigger, key }, rest) => void (await rest.post(`${one(bot)}/triggers`, trigger, { 'Idempotency-Key': key })),
  'bots.setTrigger': async ({ bot, id, trigger }, rest) => void (await rest.put(`${one(bot)}/triggers/${seg(id)}`, trigger)),
  'bots.removeTrigger': async ({ bot, id }, rest) => void (await rest.delete(`${one(bot)}/triggers/${seg(id)}`)),
  'bots.proposals': async ({ bot }, rest) => proposalsOf(await rest.get(`${one(bot)}/setup`)),
  'bots.acceptProposal': async ({ bot, id, zone }, rest) => proposalsOf(await rest.post(`${one(bot)}/setup/proposals/${seg(id)}/accept`, { timezone: zone })),
  'bots.rejectProposal': async ({ bot, id }, rest) => proposalsOf(await rest.post(`${one(bot)}/setup/proposals/${seg(id)}/reject`, {})),
  'bots.undoProposal': async ({ bot, id }, rest) => proposalsOf(await rest.post(`${one(bot)}/setup/proposals/${seg(id)}/undo`, {})),
  'bots.preview': async ({ bot, change }, rest) => {
    const preview = readPreview(await rest.post(`${one(bot)}/setup/preview`, wireChange(change)))
    if (!preview) throw new GatewayError("Couldn't load the preview. Try again.", 502, null, null)
    return preview
  },
  'bots.newProposals': async (_p, rest) => {
    try {
      return list(obj(await rest.get(`${BOTS}/proposals`)).proposals).flatMap((raw) => readNewBot(raw) ?? [])
    } catch (error) {
      // An older Gateway: no bot proposes another there.
      if (error instanceof GatewayError && error.status === 404) return []
      throw error
    }
  },
  'bots.acceptNewBot': async ({ id, zone }, rest) => had(readBot(obj(await rest.post(`${BOTS}/proposals/${seg(id)}/accept`, { timezone: zone })).bot)),
  'bots.rejectNewBot': async ({ id }, rest) => void (await rest.post(`${BOTS}/proposals/${seg(id)}/reject`, {})),
  'bots.slackChannels': (_p, rest) =>
    everyPage(async (after) => {
      const page = obj(await rest.post('/v1/connectors/slack/channels/read', { limit: 200, ...(after ? { after } : {}) }))
      return { found: list(page.channels).flatMap((c) => (str(c.id) && c.is_im !== true && c.is_mpim !== true ? [{ id: str(c.id), name: str(c.name) }] : [])), next: str(page.next) }
    }),
  'bots.linearTeams': (_p, rest) =>
    everyPage(async (after) => {
      const page = obj(await rest.post('/v1/connectors/linear/teams/read', { first: 50, ...(after ? { after } : {}) }))
      return { found: list(page.teams).flatMap((t) => (str(t.id) ? [{ id: str(t.id), name: str(t.name) }] : [])), next: str(page.next) }
    }),
})
