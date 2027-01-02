import { threadMachine } from './board'
import { logOf, viewOf } from './reads'
import { type Event, START, text, tool, turnEnd } from '../data'
import type { World } from '../world'
import { part, Refused, type Request, type Routes } from '../routes'

// Bots, their triggers, their runs and the history that a run's machine sends up. `world.rest.bots` is what a world
// starts with. A message starts a run that works for some seconds, on the clock of the fake.

type Fields = Record<string, unknown>
export interface FakeBot extends Fields {
  id: string
  name: string
  ownerKind: 'person' | 'company'
  paused?: boolean
}
export interface FakeRun extends Fields {
  id: string
  status: string
  queuedAt: string
}
export interface FakeProposal {
  id: string
  runId: string
  state: 'open' | 'accepted' | 'replaced' | 'applied' | 'undone' | 'rejected'
  outdated: boolean
  change: Fields
  preview?: Fields
  /** In epoch ms. */
  createdAt?: number
  settledAt?: number | null
  /** In epoch ms, while the change is in force and can still be undone. */
  undoUntil?: number
  /** The setup before the change, which an undo puts back. Not sent. */
  before?: { job: unknown; projects: unknown; triggers: Fields[] }
}
/** A bot that a bot proposes to make. `fromBotId` and `runId` are not in every Gateway's answer. */
export interface FakeNewBot {
  id: string
  fromBotId?: string
  runId?: string
  state: 'open' | 'accepted' | 'replaced' | 'rejected'
  name: string
  job: string
  projects: string[]
  triggers: Fields[]
  runtime?: Fields
  createdAt: number
  settledAt: number | null
  botId?: string
}
export interface FakeBots {
  bots?: FakeBot[]
  /** The newest first. */
  runs?: Record<string, FakeRun[]>
  triggers?: Record<string, Fields[]>
  /** The events of each session. `refused`: another's. `off`: its machine keeps no history. */
  logs?: Record<string, Event[] | 'refused' | 'off' | 'starting'>
  /** What a call answers in place of its own, by the route, such as `'PATCH /v1/bots/:bot': 'agent_model_mismatch'`. */
  refuse?: Record<string, { status: number; code: string; message: string }>
  /** The bots that keep one conversation, and its session. */
  talks?: Record<string, { generation: number; sessionId?: string; needsSignIn?: boolean }>
  /** No budget is left: a run by hand is taken, and fails before it starts. */
  broke?: boolean
  /** The person's app asked for runs on their plan before: such a run waits for it, and the budget pays for none. */
  onPlan?: boolean
  /** What a bot proposes to change of itself, by the bot. `next`: what one proposes at the end of its next run by a message. */
  setups?: Record<string, FakeProposal[]>
  next?: Fields
  /** The new bots that bots propose. */
  newBots?: FakeNewBot[]
  /** An older Gateway: the newest runs, and no cursor. */
  noCursor?: boolean
}
interface State extends Required<Omit<FakeBots, 'next' | 'noCursor' | 'broke' | 'onPlan'>> {
  broke: boolean
  onPlan: boolean
  began: number
  noCursor: boolean
  next?: Fields
  made: number
  /** What a message's run does, and when. */
  moves: { at: number; bot: string; run: string; do: 'start' | 'end' }[]
}

const state = (world: World): State =>
  part(world, 'botState', () => {
    const { bots = [], runs = {}, triggers = {}, logs = {}, refuse = {}, talks = {}, setups = {}, newBots = [], next, noCursor = false, broke = false, onPlan = false } = (world.rest?.bots ?? {}) as FakeBots
    return { bots, runs, triggers, logs, refuse, talks, setups, newBots, next, noCursor, broke, onPlan, began: Date.now(), made: 0, moves: [] }
  })
const clock = (s: State) => START + Date.now() - s.began
const iso = (at: number) => new Date(at).toISOString()

/** Brings the runs of messages up to the time it is. */
function settle(s: State) {
  const now = clock(s)
  for (const move of s.moves.filter(({ at }) => at <= now)) {
    const run = s.runs[move.bot]?.find(({ id }) => id === move.run)
    if (!run) continue
    const talk = s.talks[move.bot]
    const session = talk ? (talk.sessionId ??= `cs_talk_${talk.generation}`) : `cs_${run.id}`
    const before = talk && Array.isArray(s.logs[session]) ? (s.logs[session] as Event[]) : []
    if (move.do === 'start' && run.status === 'queued') {
      const name = s.bots.find(({ id }) => id === move.bot)?.name
      Object.assign(run, { status: 'running', attempt: 1, startedAt: iso(move.at), sessions: [{ id: session, role: 'run', attempt: 1 }] })
      if (talk) run.turn = { ...(run.turn as Fields), sessionId: session, state: 'accepted', startEvent: before.length + 1 }
      s.logs[session] = [...before, { kind: 'user', text: `You are ${name}. ${String(run.message)}` }, { kind: 'turnStart', turnId: `t_${run.id}` }, ...tool('Bash', { command: 'gh run list --limit 5' }, 'success  main  docs')]
    } else if (move.do === 'end' && run.status === 'running') {
      const asks = run.message ? s.next : undefined
      const said = asks ? 'Here is what I understood.' : 'All five checks pass on `main`. Nothing needs you.'
      if (asks) s.setups[move.bot] = [{ id: `bsp_${run.id}`, runId: run.id, state: 'open', outdated: false, change: asks, preview: previewOf(asks, move.at), createdAt: move.at, settledAt: null }, ...(s.setups[move.bot] ?? []).map((one) => (one.state === 'open' ? { ...one, state: 'replaced' as const, settledAt: move.at } : one))]
      Object.assign(run, { status: 'done', endedAt: iso(move.at), spendMicros: 42_000, outcomeLine: asks ? said : 'All five checks pass.' })
      s.logs[session] = [...(s.logs[session] as Event[]), text(said), turnEnd(`t_${run.id}`, { durationMs: 6000 })]
      if (talk) run.turn = { ...(run.turn as Fields), state: 'done', endEvent: s.logs[session].length }
    }
  }
  s.moves = s.moves.filter(({ at }) => at > now)
}

const read = (request: Request, route: string): State => {
  const s = state(request.world)
  settle(s)
  const no = s.refuse[route]
  if (no) throw new Refused(no.status, no.code, no.message)
  return s
}
const admin = (world: World) => (world.rest?.org as { id?: string } | undefined)?.id !== 'org_beta'
const theBot = (s: State, id: string | undefined) => {
  const bot = s.bots.find((one) => one.id === id)
  if (!bot) throw new Refused(404, 'bot_not_found', 'No such bot.')
  return bot
}
/** Their own, or a company's for an admin. */
const mine = (request: Request, s: State) => {
  const bot = theBot(s, request.params.bot)
  if (bot.ownerKind === 'company' && !admin(request.world)) throw new Refused(403, 'forbidden', 'Only an admin can change a company bot.')
  return bot
}
/** It starts a moment later, unless another run is under way. */
function begin(s: State, bot: string, run: FakeRun) {
  s.runs[bot] = [run, ...(s.runs[bot] ?? [])]
  if (s.runs[bot]!.some(({ status }) => status === 'running')) return
  if (s.onPlan && s.bots.find(({ id, agent }) => id === bot && agent !== 'codex')?.pays === 'plan') return void (run.reason = { code: 'waiting_for_computer' })
  soon(s, bot, run)
}
function soon(s: State, bot: string, run: FakeRun) {
  const now = clock(s)
  s.moves.push({ at: now + 1500, bot, run: run.id, do: 'start' }, { at: now + 7500, bot, run: run.id, do: 'end' })
}
const only = (body: unknown, ...allowed: string[]) => {
  for (const key of Object.keys((body ?? {}) as object)) if (!allowed.includes(key)) throw new Refused(400, 'invalid_request', `Failed to deserialize the JSON body: unknown field \`${key}\``)
  return (body ?? {}) as Fields
}
const keyed = ({ headers }: Request) => {
  if (!headers['idempotency-key']) throw new Refused(400, 'idempotency_key_required', 'Send an Idempotency-Key.')
}
const CHOICE = ['agent', 'model', 'effort', 'fast', 'pays']
const fits = ({ agent, model }: Fields) => {
  if (typeof model === 'string' && String(agent).startsWith('claude') !== model.includes('claude')) throw new Refused(400, 'agent_model_mismatch', 'This agent cannot run this model.')
}
const TRIGGER = ['kind', 'prompt', 'schedule', 'filter', 'notify', 'reportTo', 'maxRunsPerDay', 'overlap', 'catchUp', 'allowedSenders', 'enabled']
const CHANGE = ['instructions', 'projects', 'addTriggers', 'removeTriggers', 'connect']
const DAY = 86_400_000

/** How far the clock of `zone` is ahead of UTC at `at`, in ms. */
function aheadOf(zone: string, at: number) {
  try {
    const part = Object.fromEntries(new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' }).formatToParts(at).map(({ type, value }) => [type, Number(value)]))
    return Date.UTC(part.year!, part.month! - 1, part.day, part.hour, part.minute) - Math.floor(at / 60_000) * 60_000
  } catch {
    return 0
  }
}
/** The next three times of a schedule, in epoch ms, in its own zone or else UTC: enough cron for `M H * * 1-5` and `M H * * 5`. */
function nextRuns({ cron, everySeconds, timezone }: { cron?: string; everySeconds?: number; timezone?: string }, after: number): number[] {
  if (everySeconds) return [1, 2, 3].map((n) => after + n * everySeconds * 1000)
  const [minute, hour, , , weekday = '*'] = String(cron ?? '0 9 * * *').split(' ')
  const ahead = aheadOf(timezone || 'UTC', after)
  const runs: number[] = []
  for (let day = Math.floor((after + ahead) / DAY) * DAY; runs.length < 3; day += DAY) {
    const at = day + (Number(hour) || 0) * 3_600_000 + (Number(minute) || 0) * 60_000 - ahead
    const dow = new Date(day).getUTCDay()
    const fits = weekday === '*' || (weekday === '1-5' ? dow >= 1 && dow <= 5 : weekday.split(',').map(Number).includes(dow))
    if (at > after && fits) runs.push(at)
  }
  return runs
}
const HOUR = 3_600_000
/** What each trigger of a change would have done. A GitHub trigger saw two pushes; Slack keeps no events. */
export function previewOf(change: Fields, at: number): Fields {
  const triggers = ((change.addTriggers ?? []) as Fields[]).map((trigger, index) =>
    trigger.kind === 'time'
      ? { index, kind: 'time', nextRuns: nextRuns((trigger.schedule ?? {}) as Fields, at) }
      : trigger.kind === 'github'
        ? { index, kind: 'github', events: [{ at: at - 2 * HOUR, summary: 'Push to main: Fix the quick start' }, { at: at - 26 * HOUR, summary: 'Push to main: Rename the CLI flags' }] }
        : { index, kind: trigger.kind, events: [], reason: trigger.kind === 'slack' ? 'events_not_kept' : 'no_recent_events' },
  )
  return { triggers }
}
/** A proposal as Gateway sends it: `undoUntil` only while it can still be undone. */
const sent = (now: number) => ({ before: _, undoUntil, ...one }: FakeProposal) => ({ ...one, ...(undoUntil && undoUntil > now && { undoUntil }) })
const setupOf = (s: State, bot: FakeBot) => ({ botId: bot.id, instructions: bot.job, projects: bot.projects, triggers: s.triggers[bot.id] ?? [], availableProjects: [{ id: 'pr_docs', name: 'docs' }], proposals: (s.setups[bot.id] ?? []).map(sent(clock(s))), selfSetup: 'propose' })
const proposalOf = (s: State, bot: FakeBot, id: string | undefined) => {
  const one = s.setups[bot.id]?.find((proposal) => proposal.id === id)
  if (!one) throw new Refused(404, 'not_found', 'No such proposal.')
  return one
}
/** Only an open one can be answered: a newer one took the place of a replaced one. */
const stillOpen = (one: FakeProposal | FakeNewBot) => {
  if (one.state === 'replaced') throw new Refused(409, 'bot_setup_replaced', 'The bot proposed something newer.')
  if (one.state !== 'open') throw new Refused(409, 'bot_setup_decided', 'This proposal was decided.')
}
const newBotOf = (s: State, id: string | undefined) => {
  const one = s.newBots.find((proposal) => proposal.id === id)
  if (!one) throw new Refused(404, 'not_found', 'No such proposal.')
  stillOpen(one)
  return one
}
/** A trigger as the yes makes it. A schedule that names no zone runs in the person's. */
const made = (s: State, trigger: Fields, timezone: unknown) => ({ id: `btr_new${++s.made}`, enabled: true, allowedSenders: [], ...trigger, ...(trigger.schedule ? { schedule: { timezone, ...(trigger.schedule as Fields) } } : {}) })
const chatOf = (bot: string) => `bss_${bot}`

export default {
  // Gateway's view of the company bots for those who see everybody's spend.
  'GET /v1/orgs/bots': (request) => {
    const s = read(request, 'GET /v1/orgs/bots')
    if (!admin(request.world)) throw new Refused(403, 'role_required', 'Only owners and admins see this.')
    const ago = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString()
    return {
      windowStart: ago(30),
      bots: s.bots
        .filter((bot) => bot.ownerKind === 'company')
        .map((bot, i) => ({ id: bot.id, name: bot.name, createdBy: i % 2 ? 'u_ana' : 'u_sam', createdAt: ago(90), spendWindowMicros: [12_400_000, 310_000, 0][i % 3], spendTotalMicros: [86_900_000, 4_020_000, 750_000][i % 3], ...(i % 3 < 2 && { lastRunAt: ago(i + 1) }), idle: i % 3 === 2, ...(i % 3 === 2 && { idleSince: ago(44) }) })),
    }
  },
  'GET /v1/bots': (request) => ({ bots: read(request, 'GET /v1/bots').bots }),
  'POST /v1/bots': (request) => {
    const s = read(request, 'POST /v1/bots')
    keyed(request)
    const body = only(request.body, 'name', 'job', 'greeting', 'avatar', 'ownerKind', 'runsOn', 'projects', 'audience', 'trust', ...CHOICE)
    if (body.ownerKind === 'company' && !admin(request.world)) throw new Refused(403, 'forbidden', 'Only an admin can make a company bot.')
    if (body.ownerKind === 'company' && body.pays === 'plan') throw new Refused(400, 'company_bot_pays_budget', "A company bot can't use a personal plan.")
    fits(body)
    if (s.bots.some(({ name }) => name === body.name)) throw new Refused(409, 'bot_name_taken', 'You have a bot with this name.')
    const bot = { id: `bot_new${++s.made}`, projects: [], paused: false, fast: false, ...body } as unknown as FakeBot
    s.bots.push(bot)
    return bot
  },
  'POST /v1/bots/plan/claim': (request) => {
    const s = read(request, 'POST /v1/bots/plan/claim')
    keyed(request)
    const { agents } = only(request.body, 'computerId', 'agents', 'usedUpUntilMs')
    s.onPlan = true
    if (!(agents as string[]).length) return
    for (const bot of s.bots.filter(({ pays, ownerKind, agent }) => pays === 'plan' && ownerKind === 'person' && (agents as unknown[]).includes(agent))) {
      const run = s.runs[bot.id]?.findLast(({ status }) => status === 'queued')
      if (!run || s.runs[bot.id]!.some(({ status }) => status === 'running') || s.moves.some((move) => move.run === run.id)) continue
      delete run.reason
      soon(s, bot.id, run)
      return { run, sessionId: `cs_${run.id}`, machineId: `cm_${run.id}` }
    }
  },
  'GET /v1/bots/:bot': (request) => theBot(read(request, 'GET /v1/bots/:bot'), request.params.bot),
  'PATCH /v1/bots/:bot': (request) => {
    const bot = mine(request, read(request, 'PATCH /v1/bots/:bot'))
    const next = { ...bot, ...only(request.body, 'name', 'job', 'projects', 'audience', 'trust', 'runsOn', ...CHOICE) }
    if (next.ownerKind === 'company' && next.pays === 'plan') throw new Refused(400, 'company_bot_pays_budget', "A company bot can't use a personal plan.")
    fits(next)
    return Object.assign(bot, next)
  },
  'DELETE /v1/bots/:bot': (request) => {
    const s = read(request, 'DELETE /v1/bots/:bot')
    const bot = mine(request, s)
    s.bots.splice(s.bots.indexOf(bot), 1)
  },
  'POST /v1/bots/:bot/pause': (request) => Object.assign(mine(request, read(request, 'POST /v1/bots/:bot/pause')), { paused: true, pausedReason: 'owner' }),
  'POST /v1/bots/:bot/resume': (request) => {
    const bot = mine(request, read(request, 'POST /v1/bots/:bot/resume'))
    if (!['owner', 'admin'].includes(String(bot.pausedReason))) throw new Refused(409, 'pause_not_yours', 'This pause ends by itself.')
    return Object.assign(bot, { paused: false, pausedReason: null })
  },
  'GET /v1/bots/:bot/runs': (request) => {
    const s = read(request, 'GET /v1/bots/:bot/runs')
    const all = s.runs[theBot(s, request.params.bot).id] ?? []
    const limit = Math.min(100, Number(request.query.get('limit') ?? 20))
    if (s.noCursor) return { runs: all.slice(0, limit) }
    const before = request.query.get('before')
    const from = before ? all.findIndex(({ id }) => id === before) + 1 : 0
    const runs = all.slice(from, from + limit)
    return { runs, nextBefore: from + limit < all.length ? runs.at(-1)!.id : null }
  },
  'POST /v1/bots/:bot/runs': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/runs')
    keyed(request)
    only(request.body, 'prompt')
    const bot = mine(request, s)
    if (bot.paused) throw new Refused(409, 'bot_paused', 'the bot is paused: resume it first')
    const run: FakeRun = { id: `brun_h${++s.made}`, botId: bot.id, status: 'queued', attempt: 0, queuedAt: iso(clock(s)), source: 'manual', sessions: [], spendMicros: 0 }
    const talk = s.talks[bot.id]
    if (talk) run.turn = { kind: 'run_now', generation: talk.generation, state: 'queued' }
    if (s.broke) s.runs[bot.id] = [{ ...run, status: 'failed', endedAt: run.queuedAt, reason: { code: 'budget_limit', level: 'org' } }, ...(s.runs[bot.id] ?? [])]
    else begin(s, bot.id, run)
    return run
  },
  'POST /v1/bots/:bot/runs/:run/cancel': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/runs/:run/cancel')
    const run = s.runs[mine(request, s).id]?.find(({ id }) => id === request.params.run)
    if (!run) throw new Refused(404, 'run_not_found', 'No such run.')
    if (run.status !== 'queued') throw new Refused(409, 'run_started', 'The run started.')
    return Object.assign(run, { status: 'cancelled', endedAt: iso(clock(s)) })
  },
  'POST /v1/bots/:bot/sessions': (request) => ({ id: chatOf(theBot(read(request, 'POST /v1/bots/:bot/sessions'), request.params.bot).id) }),
  'GET /v1/bots/:bot/sessions/:chat': (request) => {
    const s = read(request, 'GET /v1/bots/:bot/sessions/:chat')
    const bot = theBot(s, request.params.bot).id
    return { session: { id: request.params.chat, kind: 'bot', botId: bot, conversation: s.talks[bot] ?? null }, runs: (s.runs[bot] ?? []).slice(0, 50) }
  },
  'POST /v1/bots/:bot/sessions/:chat/fresh': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/sessions/:chat/fresh')
    keyed(request)
    const talk = s.talks[mine(request, s).id]
    if (!talk) throw new Refused(404, 'not_found', 'No conversation.')
    s.talks[request.params.bot!] = { generation: talk.generation + 1 }
  },
  'POST /v1/bots/:bot/runs/:run/skip': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/runs/:run/skip')
    keyed(request)
    const all = s.runs[mine(request, s).id] ?? []
    const run = all.find(({ id }) => id === request.params.run)
    if (run?.status !== 'queued') throw new Refused(409, 'run_started', 'The run started.')
    const group = (run.turn as Fields | undefined)?.group
    for (const one of all) if (one === run || (one.status === 'queued' && group && (one.turn as Fields | undefined)?.group === group)) Object.assign(one, { status: 'cancelled', endedAt: iso(clock(s)), turn: { ...(one.turn as Fields), state: 'cancelled', skipped: true } })
  },
  'POST /v1/bots/:bot/runs/:run/stop': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/runs/:run/stop')
    keyed(request)
    const run = s.runs[mine(request, s).id]?.find(({ id }) => id === request.params.run)
    if (run?.status !== 'running') throw new Refused(409, 'run_ended', 'The run ended.')
    const turn = run.turn as Fields
    const log = s.logs[String(turn.sessionId)] as Event[]
    s.logs[String(turn.sessionId)] = [...log, turnEnd('t_stop', { status: 'interrupted' })]
    Object.assign(run, { status: 'cancelled', endedAt: iso(clock(s)), turn: { ...turn, state: 'stopped', endEvent: log.length + 1 } })
  },
  'POST /v1/bots/:bot/sessions/:chat/messages': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/sessions/:chat/messages')
    keyed(request)
    const bot = theBot(s, request.params.bot)
    const said = String(only(request.body, 'text').text ?? '').trim()
    if (!said) throw new Refused(400, 'invalid_request', 'Write a message first.')
    if (bot.paused && bot.pausedReason !== 'quota') throw new Refused(409, 'bot_paused', 'The bot is paused.')
    const now = clock(s)
    const run: FakeRun = { id: `brun_m${++s.made}`, botId: bot.id, status: 'queued', attempt: 0, queuedAt: iso(now), message: said, botSessionId: request.params.chat, source: 'chat', sessions: [], spendMicros: 0 }
    const talk = s.talks[bot.id]
    if (talk) run.turn = { kind: 'message', generation: talk.generation, state: 'queued' }
    begin(s, bot.id, run)
    return run
  },
  'GET /v1/bots/:bot/setup': (request) => {
    const s = read(request, 'GET /v1/bots/:bot/setup')
    return setupOf(s, theBot(s, request.params.bot))
  },
  'POST /v1/bots/:bot/setup/proposals/:id/accept': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/setup/proposals/:id/accept')
    const bot = mine(request, s)
    const { timezone } = only(request.body, 'timezone')
    const one = proposalOf(s, bot, request.params.id)
    // Again on an accepted one changes nothing.
    if (one.state === 'accepted') return setupOf(s, bot)
    stillOpen(one)
    if (one.outdated) throw new Refused(409, 'bot_setup_changed', 'The setup changed since.')
    const { instructions, projects, addTriggers = [], removeTriggers = [] } = one.change as { instructions?: string; projects?: string[]; addTriggers?: Fields[]; removeTriggers?: string[] }
    const now = clock(s)
    one.before = { job: bot.job, projects: bot.projects, triggers: s.triggers[bot.id] ?? [] }
    Object.assign(bot, { ...(instructions && { job: instructions }), ...(projects && { projects }) })
    s.triggers[bot.id] = [...(s.triggers[bot.id] ?? []).filter(({ id }) => !removeTriggers.includes(String(id))), ...addTriggers.map((trigger) => made(s, trigger, timezone))]
    Object.assign(one, { state: 'accepted', settledAt: now, undoUntil: now + DAY })
    return setupOf(s, bot)
  },
  'POST /v1/bots/:bot/setup/proposals/:id/reject': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/setup/proposals/:id/reject')
    const bot = mine(request, s)
    only(request.body)
    const one = proposalOf(s, bot, request.params.id)
    stillOpen(one)
    Object.assign(one, { state: 'rejected', settledAt: clock(s) })
    return setupOf(s, bot)
  },
  // An accepted or applied one, while its time lasts: the setup is as it was before it.
  'POST /v1/bots/:bot/setup/proposals/:id/undo': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/setup/proposals/:id/undo')
    const bot = mine(request, s)
    only(request.body)
    const one = proposalOf(s, bot, request.params.id)
    if (one.state !== 'accepted' && one.state !== 'applied') throw new Refused(409, 'bot_setup_decided', 'This proposal is not in force.')
    if (!one.undoUntil || one.undoUntil <= clock(s)) throw new Refused(409, 'bot_setup_undo_expired', 'The time to undo it ended.')
    if (one.outdated || !one.before) throw new Refused(409, 'bot_setup_changed', 'The setup changed since.')
    Object.assign(bot, { job: one.before.job, projects: one.before.projects })
    s.triggers[bot.id] = one.before.triggers
    Object.assign(one, { state: 'undone', settledAt: clock(s) })
    delete one.undoUntil
    delete one.before
    return setupOf(s, bot)
  },
  'POST /v1/bots/:bot/setup/preview': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/setup/preview')
    theBot(s, request.params.bot)
    return previewOf(only(request.body, ...CHANGE), clock(s))
  },
  // The person's new-bot proposals, from any bot, decided ones too.
  'GET /v1/bots/proposals': (request) => ({ proposals: read(request, 'GET /v1/bots/proposals').newBots }),
  'POST /v1/bots/proposals/:id/accept': (request) => {
    const s = read(request, 'POST /v1/bots/proposals/:id/accept')
    const { timezone } = only(request.body, 'timezone')
    const one = newBotOf(s, request.params.id)
    const { name, job, projects, triggers } = one
    if (s.bots.some((bot) => bot.name === name)) throw new Refused(409, 'bot_name_taken', 'You have a bot with this name.')
    const bot = { id: `bot_new${++s.made}`, kind: 'bot', name, job, avatar: '', ownerKind: 'person', agent: 'claude-code', fast: false, pays: 'credits', runsOn: 'cloud', projects, audience: 'projects', trust: 'ask_first', paused: false } as FakeBot
    s.bots.push(bot)
    s.triggers[bot.id] = triggers.map((trigger) => made(s, trigger, timezone))
    Object.assign(one, { state: 'accepted', botId: bot.id, settledAt: clock(s) })
    return { proposal: one, bot }
  },
  'POST /v1/bots/proposals/:id/reject': (request) => {
    const s = read(request, 'POST /v1/bots/proposals/:id/reject')
    only(request.body)
    return { proposal: Object.assign(newBotOf(s, request.params.id), { state: 'rejected', settledAt: clock(s) }) }
  },
  'GET /v1/bots/:bot/triggers': (request) => {
    const s = read(request, 'GET /v1/bots/:bot/triggers')
    return { triggers: s.triggers[theBot(s, request.params.bot).id] ?? [] }
  },
  'POST /v1/bots/:bot/triggers': (request) => {
    const s = read(request, 'POST /v1/bots/:bot/triggers')
    keyed(request)
    const trigger = { id: `btr_new${++s.made}`, enabled: true, allowedSenders: ['u_sam'], ...only(request.body, ...TRIGGER) }
    ;(s.triggers[mine(request, s).id] ??= []).push(trigger)
    return trigger
  },
  'PUT /v1/bots/:bot/triggers/:id': (request) => {
    const s = read(request, 'PUT /v1/bots/:bot/triggers/:id')
    const all = s.triggers[mine(request, s).id] ?? []
    const at = all.findIndex(({ id }) => id === request.params.id)
    if (at < 0) throw new Refused(404, 'trigger_not_found', 'No such trigger.')
    return (all[at] = { id: request.params.id, enabled: true, ...only(request.body, ...TRIGGER) })
  },
  'DELETE /v1/bots/:bot/triggers/:id': (request) => {
    const s = read(request, 'DELETE /v1/bots/:bot/triggers/:id')
    const bot = mine(request, s).id
    s.triggers[bot] = (s.triggers[bot] ?? []).filter(({ id }) => id !== request.params.id)
  },
  // A run's session, and what its machine sent up.
  'GET /v1/sessions/:session': (request) => {
    const plan = threadMachine(request.world, request.params.session!)
    if (plan) return plan
    const log = state(request.world).logs[request.params.session!]
    const other = !log && viewOf(request.world, request.params.session!)
    if (other) return other
    if (!log || log === 'refused') throw new Refused(403, 'forbidden', 'Not yours.')
    return log === 'starting' ? { id: request.params.session } : { id: request.params.session, machine: { id: 'cm_bot' }, threadId: request.params.session }
  },
  'GET /v1/cloud/machines/:machine/history/:thread/events': (request) => {
    const s = read(request, 'GET /v1/cloud/machines/:machine/history/:thread/events')
    const log = s.logs[request.params.thread!] ?? logOf(request.world, request.params.thread!)
    if (!Array.isArray(log)) return { enabled: false, events: [] }
    const limit = Number(request.query.get('limit') ?? 500)
    const before = request.query.get('before')
    // With neither, the last ones.
    const after = request.query.has('after') ? Number(request.query.get('after')) : Math.max(0, (before ? Number(before) - 1 : log.length) - limit)
    return { enabled: true, firstSeq: 1, lastSeq: log.length, events: log.map((event, i) => ({ seq: i + 1, at: START - 60_000 + i * 1500, body: event.kind === 'omitted' ? null : JSON.stringify(event) })).slice(after, after + limit) }
  },
  'POST /v1/sessions/:session/stop': (request) => {
    const s = read(request, 'POST /v1/sessions/:session/stop')
    for (const all of Object.values(s.runs))
      for (const run of all)
        if ((run.sessions as { id: string }[] | undefined)?.some(({ id }) => id === request.params.session) && run.status === 'running') {
          Object.assign(run, { status: 'cancelled', endedAt: iso(clock(s)) })
          const log = s.logs[request.params.session!]
          if (Array.isArray(log)) s.logs[request.params.session!] = [...log, turnEnd('t_stop', { status: 'interrupted' })]
        }
  },
  'POST /v1/connectors/slack/channels/read': () => ({ channels: [{ id: 'C0DEPLOY', name: 'deploys' }, { id: 'C0ENG', name: 'engineering' }, { id: 'D0SAM', name: 'sam', is_im: true }], next: null }),
  'POST /v1/connectors/linear/teams/read': () => ({ teams: [{ id: 'lt_core', name: 'Core' }, { id: 'lt_web', name: 'Web' }], next: null }),
} satisfies Routes
