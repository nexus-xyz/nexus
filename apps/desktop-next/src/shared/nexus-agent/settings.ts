import { type ContextItem, type ContextKind, contextOf, missingOf, SKILLS } from './context'
import { Gateway, GatewayError } from '../gateway'
import type { Rest, RestHandlers } from '../rest/api'
import { AUTO_JOIN, type Meetings, type Place, PLACES, type RunsOn } from '../rest/nexus'
import { bool, list, num, obj, type Obj, seg, str, strings } from '../rest/read'
import { type AgentAnswer, agentCall, refusalOf } from './call'
import { safeUrl } from './cards'
import { fieldsOf, NAME_MAX, type NexusVoice, voiceOf } from './personality'
import { routineOf, type RoutineProposal, routinesOf, type RoutinesView, runOf } from './routines'
import { agentTarget } from './target'
import { changedOf, holdsSecret, usesOf, vaultOf } from './vault'
import { hourOf, LOOK_AT } from './words'

// The settings of Nexus, read from the agent service (crates/nexus-assistant/src/agent_{memory,approvals,trust,privacy,
// watches}.rs). What says what it may do is read strictly: a page never shows a rule that it is not sure of.

export interface AnswerModel {
  model: string
  models: { id: string; name: string; maker: string }[]
}

/** What a person reads the first time they are about to ask Nexus. */
export interface Intro {
  starters: string[]
  /** The names of what it can read for them. */
  reads: string[]
}

/** Nexus looks for work each weekday morning, for this person. It only offers. */
export interface Look {
  id: string
  /** `09:00`, where the person is. */
  at: string
}
export interface Looks {
  on: Look | null
}
export interface Note {
  id: string
  text: string
  createdAt: string
  editedAt?: string
  /** people, preferences, places, routines. Any other is a plain note. */
  kind?: string
  /** `dm`: used in direct messages only. `channel`: only in the channel it was said in. */
  audience: string
  platform?: string
  source?: { kind: string; surface?: string; from?: string; import?: string }
}
export interface MemoryView {
  notes: Note[]
  /** False: it cannot be edited or paused here, only read and forgotten. */
  controls: boolean
  /** Undefined: the service does not say whether it learns by itself. */
  paused?: boolean
}
export interface Imported {
  id: string
  added: number
  skipped: number
}

export const LEVELS = ['never', 'ask_first', 'replies', 'trusted'] as const
export type TrustLevel = (typeof LEVELS)[number]
export interface Trust {
  userId: string
  level: TrustLevel
  /** What the organization's limit leaves of it. */
  effective: TrustLevel
}
export interface Rule {
  id: string
  kind: string
  to?: string
  since: string
}
export interface ApprovalsView {
  /** False: this organization has no tiers, so each write asks by its card alone. */
  tiers: boolean
  spendLimitUsd: string
  /** The person set it. */
  ownLine: boolean
  defaultSpendLimitUsd: string
  maxSpendLimitUsd: string
  rules: Rule[]
  /** Messages that go out as the person end with "Sent using Nexus". Undefined: the service has no choice about it. */
  signs?: boolean
  expiresAfterMinutes?: number
  /** Undefined: the service has no levels for people. */
  trust?: Trust[]
  trustCap: TrustLevel
}

export interface PauseView {
  paused: boolean
  at?: string
}
export interface Account {
  connector: string
  account: string
  mine: boolean
  reads: string[]
  writes: string[]
  never: string[]
  error?: string
}
export interface PrivacyView {
  pause: PauseView
  links: { id: string; label: string }[]
  linksError?: string
  accounts: Account[]
  accountsError?: string
}
export interface Revoked {
  links: number
  accounts: number
  failed: number
}

export type Cadence = 'often' | 'hourly' | 'daily'
export type Target = { kind: 'pull' | 'issue'; repo: string; number: number } | { kind: 'spend'; over: string }
export interface Firing {
  at: string
  from?: string
  to: string
  told: string[]
}
export interface Watch {
  id: string
  target: Target
  title?: string
  every: boolean
  cadence: Cadence
  until: string
  tells: string[]
  paused: boolean
  since: string
  said: string
  link: string
  lastFired?: Firing
  ended?: string
}
export interface WatchesView {
  watches: Watch[]
  max: number
}
export type WatchChange = Partial<{ cadence: Cadence; days: number; every: boolean; tells: string[]; paused: boolean }>

/** What `/` and `@` offer in its message box. */
export interface Mentions {
  skills: { id: string; hint: string }[]
  items: ContextItem[]
  missing: ContextKind[]
}

/** A session that Nexus started. `taken`: the person took it over, so Nexus passes on none of its questions. */
export interface Child {
  id: string
  taken: boolean
}

/** What Nexus wrote this morning, as it also sends it in Slack. */
export interface Brief {
  at: string
  head: string
  lines: string[]
}

export type HoldState = 'pending' | 'sending' | 'sent' | 'failed' | 'cancelled'

/** A 200 that is not what was asked for. */
class Unread extends Error {
  constructor() {
    super('Nexus sent an answer that this version does not know. Update the app, then try again.')
  }
}
const must = <T>(value: T | undefined): T => {
  if (value === undefined) throw new Unread()
  return value
}
const day = (value: unknown): string | undefined => (Number.isNaN(Date.parse(str(value))) ? undefined : str(value))
const words = (value: unknown): string | undefined => str(value).trim() || undefined
/** All of a list, or nothing: a page about what is allowed must not leave one out unseen. */
function all<T>(value: unknown, read: (one: Obj) => T | undefined): T[] | undefined {
  if (!Array.isArray(value)) return undefined
  const found = value.map((one) => read(obj(one)))
  return found.includes(undefined) ? undefined : (found as T[])
}

// ---- Readers

export function introOf(body: unknown): Intro | null {
  const { firstOpen, starters, reads } = obj(body)
  const short = (value: unknown, most: number, chars: number) => [...new Set(strings(value).map((one) => one.trim()).filter((one) => one && one.length <= chars))].slice(0, most)
  const asks = short(starters, 3, 300)
  return firstOpen === true && asks.length ? { starters: asks, reads: short(reads, 12, 60) } : null
}

/** Whole or not at all: a line that is missing would read as a quieter day. */
export function briefOf(body: unknown): Brief | null {
  const { at, head, lines } = obj(obj(body).brief)
  const short = (value: unknown) => (str(value).length <= 400 ? words(value) : undefined)
  const said = Array.isArray(lines) && lines.length <= 3 ? lines.map(short) : [undefined]
  const first = short(head)
  return first && day(at) && !said.includes(undefined) ? { at: str(at), head: first, lines: said as string[] } : null
}

export function memoryOf(body: unknown): MemoryView {
  const { notes, learning, controls } = obj(body)
  if (!Array.isArray(notes)) throw new Unread()
  const paused = obj(learning).paused
  return {
    notes: list(notes).flatMap((one) => {
      const at = day(one.createdAt)
      if (!str(one.id) || !str(one.text).trim() || !at) return []
      const source = obj(one.source)
      return [{ id: str(one.id), text: str(one.text), createdAt: at, editedAt: day(one.editedAt), kind: words(one.kind), audience: str(one.audience) || 'dm', platform: words(one.platform), source: words(source.kind) ? { kind: str(source.kind), surface: words(source.surface), from: words(source.from), import: words(source.import) } : undefined }]
    }),
    controls: controls !== undefined && controls !== false && controls !== null,
    ...(typeof paused === 'boolean' && { paused }),
  }
}

const MONEY = /^\d{1,7}\.\d{2}$/
const levelOf = (value: unknown): TrustLevel | undefined => LEVELS.find((one) => one === value)

export function approvalsOf(body: unknown): ApprovalsView {
  const view = obj(body)
  const amounts = [view.spendLimitUsd, view.defaultSpendLimitUsd, view.maxSpendLimitUsd].map(str)
  const rules = all(view.rules, (one) => (str(one.id) && str(one.kind) && day(one.since) ? { id: str(one.id), kind: str(one.kind), to: words(one.to), since: str(one.since) } : undefined))
  if (!rules || typeof view.ownLine !== 'boolean' || amounts.some((one) => !MONEY.test(one)) || !['on', 'off'].includes(str(view.tiers))) throw new Unread()
  const minutes = num(view.expiresAfterMinutes)
  const cap = levelOf(view.trustCap)
  return {
    tiers: view.tiers === 'on',
    spendLimitUsd: amounts[0]!, defaultSpendLimitUsd: amounts[1]!, maxSpendLimitUsd: amounts[2]!, ownLine: view.ownLine, rules,
    expiresAfterMinutes: minutes !== undefined && Number.isInteger(minutes) && minutes >= 1 && minutes <= 1440 ? minutes : undefined,
    trust: all(view.trust, (one) => {
      const level = levelOf(one.level)
      return str(one.userId) && level ? { userId: str(one.userId), level, effective: levelOf(one.effective) ?? level } : undefined
    }),
    ...(typeof view.signMessages === 'boolean' && { signs: view.signMessages }),
    // Without a limit of the organization, what the service itself starts from.
    trustCap: cap && cap !== 'never' ? cap : 'replies',
  }
}

const pauseOf = (body: unknown): PauseView => {
  const { paused, pausedAt } = obj(body)
  if (typeof paused !== 'boolean') throw new Unread()
  return { paused, ...(paused && { at: day(pausedAt) }) }
}

export function privacyOf(body: unknown): PrivacyView {
  const view = obj(body)
  return {
    pause: pauseOf(view.pause),
    links: must(all(view.links, (one) => (str(one.id) && words(one.label) ? { id: str(one.id), label: str(one.label) } : undefined))),
    linksError: words(view.linksError),
    accounts: must(all(view.accounts, (one) => (words(one.connector) && words(one.account) && ['user', 'org'].includes(str(one.scope)) ? { connector: str(one.connector), account: str(one.account), mine: one.scope === 'user', reads: strings(one.reads), writes: strings(one.writes), never: strings(one.never), error: words(one.error) } : undefined))),
    accountsError: words(view.accountsError),
  }
}

const firingOf = (value: unknown): Firing | undefined => {
  const one = obj(value)
  return day(one.at) && words(one.to) ? { at: str(one.at), from: words(one.from), to: str(one.to), told: strings(one.told) } : undefined
}
export function targetOf(value: unknown): Target | undefined {
  const one = obj(value)
  if (one.kind === 'spend') return /^\d{1,9}(\.\d{1,6})?$/.test(str(one.over)) && Number(one.over) > 0 ? { kind: 'spend', over: str(one.over) } : undefined
  const number = num(one.number)
  if ((one.kind !== 'pull' && one.kind !== 'issue') || !/^[\w.-]{1,100}\/[\w.-]{1,100}$/.test(str(one.repo)) || !number || !Number.isInteger(number)) return undefined
  return { kind: one.kind, repo: str(one.repo), number }
}
const CADENCES = ['often', 'hourly', 'daily'] as const
export function watchOf(value: unknown): Watch | undefined {
  const one = obj(value)
  const target = targetOf(one.target)
  const cadence = CADENCES.find((each) => each === one.cadence)
  const link = safeUrl(one.link)
  if (!/^w[1-9]\d{0,3}$/.test(str(one.id)) || !target || !cadence || !link || !day(one.until) || !day(one.since)) return undefined
  return { id: str(one.id), target, title: words(one.title), every: bool(one.every), cadence, until: str(one.until), tells: strings(one.tells), paused: bool(one.paused), since: str(one.since), said: str(one.said), link, lastFired: firingOf(one.lastFired), ended: day(one.ended) }
}

// ---- Calls

/** The service is there and does not offer this: no route, or a switch that is off. */
const isOff = ({ status, body }: AgentAnswer) => status === 404 || status === 405 || (status === 503 && ['watches_off', 'routines_off', 'brief_off', 'vault_off', 'memory_off', 'agents_api_unconfigured'].includes(refusalOf({ status, body }).code))

const SAID: Record<string, string> = {
  watch_already: 'That already happened, so there is nothing to alert you about.',
  watches_full: 'You have the maximum number of alerts. Delete one first.',
  link_needed: 'Link Nexus in Slack first. Nexus checks alerts and notifies you through that link.',
  tools_needed: 'Turn on the tools of Nexus where you linked it, so it can read GitHub as you.',
  insights_needed: 'Turn on spend answers where you linked Nexus, so it can read your usage.',
  push_needed: 'A notification is how Nexus tells you, so that stays on.',
  watch_unreadable: "Couldn't load that right now. Try again in a moment.",
  watch_gone: 'This alert no longer exists.',
  vault_off: 'No password manager or card is linked to Nexus here yet.',
  routines_full: 'You have the maximum number of schedules. Delete one first.',
  routines_refused: "Your organization doesn't allow schedules. Ask an owner or admin.",
  ask_gone: 'That request is no longer waiting. Ask Nexus again.',
}

type Ask = (method: string, path: string, body?: unknown) => Promise<unknown>
type Handler = (params: never, ask: Ask, rest: Gateway) => Promise<unknown>
const OFF = Symbol('off')

function askWith(rest: Rest): Ask {
  const call = agentCall(() => (rest instanceof Gateway ? agentTarget(rest) : undefined))
  return async (method, path, body) => {
    if (rest instanceof Gateway) rest.pass()
    const answer = await call(method, path, body)
    if (answer.status >= 200 && answer.status < 300) return answer.body
    if (method === 'GET' && isOff(answer)) throw OFF
    const { code, words } = refusalOf(answer)
    throw new GatewayError(SAID[code] ?? words, answer.status, code || null, null)
  }
}

const HOLD: readonly HoldState[] = ['pending', 'sending', 'sent', 'failed', 'cancelled']
const holdState = (body: unknown): HoldState => must(HOLD.find((one) => one === str(obj(body).status)))
const lookOf = (one: Obj): Look => ({ id: must(words(one.id)), at: must(/^\d\d:\d\d$/.exec(str(obj(one.schedule).at))?.[0]) })
const modelOf = (body: unknown): AnswerModel => ({ model: must(words(obj(body).model)), models: list(body, 'models').flatMap((one) => (str(one.id) ? [{ id: str(one.id), name: str(one.name) || str(one.id), maker: str(one.maker) }] : [])) })

const onOf = (body: unknown): { on: boolean } | undefined => (typeof obj(body).enabled === 'boolean' ? { on: obj(body).enabled === true } : undefined)

/** Its refusals share codes with those of the alerts, and mean something else. */
const KEEPS: Record<string, string> = {
  link_needed: "Couldn't get the access that runs need while you're away. Try again in a moment.",
  paused: 'Nexus is paused. Resume it first.',
}
const keepRoutine = (ask: Ask, body: unknown) =>
  ask('POST', '/agent/routines', body).catch((error: unknown) => {
    throw error instanceof GatewayError && KEEPS[error.code ?? ''] ? new GatewayError(KEEPS[error.code!]!, error.status, error.code, null) : error
  })

/** A refusal of the vault, which holds no secret either. */
const vaultAsk = (ask: Ask): Ask => (method, path, body) =>
  ask(method, path, body).catch((error: unknown) => {
    throw error instanceof GatewayError && holdsSecret(error.message) ? new Unread() : error
  })

/** The person's own profile: the list holds only theirs among personal agents. Null: this Gateway keeps none. */
async function ownProfile(rest: Gateway) {
  const body = await rest.get('/v1/agents/profiles').catch((error: unknown) => {
    if (error instanceof GatewayError && error.status === 404) return null
    throw error
  })
  return body === null ? null : { own: list(body, 'data').find((one) => one.owner === 'person') }
}

const PROFILE_SAID: Record<string, string> = {
  agent_profile_name_reserved: 'Nexus keeps that name for itself or for an admin. Choose another.',
  agent_profile_name_invalid: `A name is plain text of at most ${NAME_MAX} characters.`,
  agent_profile_exists: 'These settings changed somewhere else. Try again.',
}

const meetingsOf = (body: unknown): Meetings => {
  const a = obj(body)
  const guests = must(words(a.externalGuests))
  return {
    autoJoin: must(AUTO_JOIN.find((one) => one === a.autoJoin)),
    externalGuests: guests === 'internal_only' ? 'internal_only' : 'allowed',
    stricter: guests === 'allowed' && obj(a.effective).externalGuests === 'internal_only',
  }
}

const runsOnOf = (body: unknown): RunsOn => {
  const a = obj(body)
  const place = (value: unknown) => PLACES.find((one) => one === value)
  return { place: must(place(a.runsOn)), allowed: strings(a.allowed).flatMap((one) => place(one) ?? []), limited: a.limited === true, unread: !!words(a.limitError) }
}

const calls: Record<string, Handler> = {
  'nexus.context': async (_p, ask) => {
    const skills = [...SKILLS]
    const body = await ask('GET', '/agent/context').catch((error: unknown) => {
      if (error === OFF) return undefined
      throw error
    })
    return { skills, items: contextOf(body), missing: missingOf(body) } satisfies Mentions
  },
  'nexus.model': async (_p, ask) => modelOf(await ask('GET', '/agent/model')),
  'nexus.setModel': async ({ model }: { model: string }, ask) => modelOf(await ask('PUT', '/agent/model', { model })),

  'nexus.runsOn': async (_p, ask) => runsOnOf(await ask('GET', '/agent/runs-on')),
  'nexus.setRunsOn': async ({ place }: { place: Place }, ask) => runsOnOf(await ask('PUT', '/agent/runs-on', { runsOn: place })),
  // Meetings show only while Gateway says that they are on for this person. It is off unless someone turned it on.
  'nexus.meetings': async (_p, _ask, rest) => {
    const status = await rest.get('/v1/meetings/status').catch((error: unknown) => {
      if (error instanceof GatewayError && (error.status === 404 || error.code === 'meetings_disabled')) return undefined
      throw error
    })
    return obj(status).enabled === true ? meetingsOf(await rest.get('/v1/meetings/settings')) : null
  },
  'nexus.setMeetings': async (change: Partial<Pick<Meetings, 'autoJoin' | 'externalGuests'>>, _ask, rest) => void (await rest.put('/v1/meetings/settings', change)),
  'nexus.voice': async (_p, _ask, rest) => {
    const found = await ownProfile(rest)
    return found && voiceOf(found.own)
  },
  'nexus.setVoice': async (voice: NexusVoice, _ask, rest) => {
    // Read again: a save replaces the whole profile, and what this page does not show stays as it is.
    const own = (await ownProfile(rest))?.own
    try {
      if (!own) return void (await rest.post('/v1/agents/profiles', fieldsOf(voice)))
      const { avatar, greeting, language, labels, instructions, tools, proactivity } = own
      await rest.put(`/v1/agents/profiles/${seg(str(own.id))}`, { avatar, greeting, language, labels, instructions, tools, proactivity, ...fieldsOf(voice) })
    } catch (error) {
      if (error instanceof GatewayError && error.code && PROFILE_SAID[error.code]) throw new Error(PROFILE_SAID[error.code], { cause: error })
      throw error
    }
  },

  'nexus.brief': async (_p, ask) => briefOf(await ask('GET', '/agent/brief/today')),
  'nexus.intro': async (_p, ask) => introOf(await ask('GET', '/agent/intro')),
  'nexus.firstOpen': async (_p, ask) => obj(await ask('GET', '/agent/intro')).firstOpen === true,
  'nexus.finds': async (_p, ask) => obj(await ask('GET', '/agent/intro')).find === true,
  'nexus.look': async (_p, ask) => {
    if (obj(await ask('GET', '/agent/intro')).look !== true) return null
    const kept = list(await ask('GET', '/agent/routines'), 'routines').find(({ look }) => str(obj(look).conversation))
    return { on: kept ? lookOf(kept) : null } satisfies Looks
  },
  'nexus.keepLook': async ({ session, timezone }: { session: string; timezone: string }, ask) =>
    lookOf(obj(obj(await keepRoutine(ask, { title: 'Look for work', prompt: 'Look for work you can take on.', said: `Yes, at ${hourOf(LOOK_AT)}`, schedule: { at: LOOK_AT, days: ['mon', 'tue', 'wed', 'thu', 'fri'], timezone }, look: { conversation: session } })).routine)),
  'nexus.stopLook': async ({ id }: { id: string }, ask) => void (await ask('DELETE', `/agent/routines/${seg(id)}`)),
  'nexus.routines': async (_p, ask) => {
    const body = await ask('GET', '/agent/routines')
    return { routines: routinesOf(body), max: must(num(obj(body).max)) } satisfies RoutinesView
  },
  'nexus.routine': async ({ id }: { id: string }, ask) => {
    const body = obj(await ask('GET', `/agent/routines/${seg(id)}`))
    return { routine: must(routineOf(body.routine)), runs: list(body.runs).flatMap((one) => runOf(one) ?? []) }
  },
  'nexus.keepRoutine': async ({ proposal, timezone }: { proposal: RoutineProposal; timezone: string }, ask) => must(routineOf(obj(await keepRoutine(ask, { ...proposal, schedule: { ...proposal.schedule, timezone } })).routine)),
  'nexus.deleteRoutine': async ({ id }: { id: string }, ask) => void (await ask('DELETE', `/agent/routines/${seg(id)}`)),
  'nexus.introSeen': async (_p, ask) => void (await ask('POST', '/agent/intro/seen', {})),

  'nexus.memory': async (_p, ask) => memoryOf(await ask('GET', '/agent/memory')),
  'nexus.addNote': async ({ text }: { text: string }, ask) => void (await ask('POST', '/agent/memory/notes', { text })),
  'nexus.editNote': async ({ id, text }: { id: string; text: string }, ask) => void (await ask('PATCH', `/agent/memory/notes/${seg(id)}`, { text })),
  'nexus.forgetNote': async ({ id }: { id: string }, ask) => void (await ask('DELETE', `/agent/memory/notes/${seg(id)}`)),
  'nexus.forgetAll': async (_p, ask) => void (await ask('DELETE', '/agent/memory')),
  'nexus.learn': async ({ paused }: { paused: boolean }, ask) => void (await ask('PUT', '/agent/memory/learning', { paused })),
  'nexus.summarizes': async (_p, ask) => must(onOf(await ask('GET', '/agent/compaction'))),
  'nexus.setSummarizes': async ({ on }: { on: boolean }, ask) => void (await ask('PUT', '/agent/compaction', { enabled: on })),
  'nexus.importNotes': async (params: { from: string; notes: unknown[] }, ask) => {
    const body = obj(await ask('POST', '/agent/memory/import', params))
    const id = str(obj(body.import).id)
    if (!/^imp_[\w-]+$/.test(id)) throw new Unread()
    return { id, added: list(body.added).length, skipped: list(body.skipped).length } satisfies Imported
  },
  'nexus.undoImport': async ({ id }: { id: string }, ask) => ({ forgotten: num(obj(await ask('DELETE', `/agent/memory/imports/${seg(id)}`)).forgotten) ?? 0 }),

  'nexus.approvals': async (_p, ask) => approvalsOf(await ask('GET', '/agent/approvals/settings')),
  'nexus.setSpendLine': async ({ usd }: { usd: string | null }, ask) => void (await ask('PUT', '/agent/approvals/settings', { spendLimitUsd: usd })),
  'nexus.setSigns': async ({ on }: { on: boolean }, ask) => void (await ask('PUT', '/agent/approvals/settings', { signMessages: on })),
  'nexus.setTrust': async ({ userId, level }: { userId: string; level: TrustLevel }, ask) => void (await ask('PUT', '/agent/approvals/settings', { trust: { [userId]: level } })),
  'nexus.forgetRules': async ({ id }: { id?: string }, ask) => void (await ask('DELETE', `/agent/approvals/rules${id ? `/${seg(id)}` : ''}`)),

  'nexus.privacy': async (_p, ask) => privacyOf(await ask('GET', '/agent/privacy')),
  'nexus.paused': async (_p, ask) => pauseOf(await ask('GET', '/agent/pause')),
  'nexus.pause': async ({ paused }: { paused: boolean }, ask) => pauseOf(await ask('PUT', '/agent/pause', { paused })),
  'nexus.revoke': async ({ accounts }: { accounts: boolean }, ask) => {
    const body = obj(await ask('POST', '/agent/revoke', { confirm: true, accounts }))
    const [links, gone] = [obj(body.links), obj(body.accounts)]
    if (!Array.isArray(links.ended) || !Array.isArray(gone.disconnected)) throw new Unread()
    return { links: links.ended.length, accounts: gone.disconnected.length, failed: list(links.failed).length + list(gone.failed).length } satisfies Revoked
  },

  'nexus.vault': async (_p, ask) => must(vaultOf(await vaultAsk(ask)('GET', '/agent/vault'))),
  'nexus.vaultUses': async (_p, ask) => must(usesOf(await vaultAsk(ask)('GET', '/agent/vault/activity'))),
  'nexus.limitLogin': async ({ id, to }: { id: string; to: 'each' | 'none' }, ask) => {
    const { stopped } = must(changedOf(await vaultAsk(ask)('PUT', `/agent/vault/logins/${seg(id)}`, { grant: to === 'each' ? 'each_use' : 'none' })))
    return { stopped }
  },
  'nexus.freezeCard': async ({ frozen }: { frozen: boolean }, ask) => {
    // It is frozen when the service says so, not because it was asked to.
    if (must(changedOf(await vaultAsk(ask)('PUT', '/agent/vault/card', { frozen }))).vault.card?.frozen !== frozen) throw new Unread()
  },
  'nexus.allowLogin': async ({ id, until }: { id: string; until: boolean }, ask) => {
    const { decided } = must(changedOf(await vaultAsk(ask)('POST', `/agent/vault/asks/${seg(id)}/approve`, { for: until ? 'until' : 'once' })))
    return must(decided)
  },
  'nexus.declineLogin': async ({ id }: { id: string }, ask) => {
    if (must(changedOf(await vaultAsk(ask)('POST', `/agent/vault/asks/${seg(id)}/decline`, {}))).decided !== 'declined') throw new Unread()
  },

  'nexus.watches': async (_p, ask) => {
    const body = await ask('GET', '/agent/watches')
    return { watches: list(body, 'watches').flatMap((one) => watchOf(one) ?? []), max: must(num(obj(body).max)) } satisfies WatchesView
  },
  'nexus.watch': async ({ id }: { id: string }, ask) => {
    const body = obj(await ask('GET', `/agent/watches/${seg(id)}`))
    return { watch: must(watchOf(body.watch)), history: list(body.history).flatMap((one) => firingOf(one) ?? []) }
  },
  'nexus.keepWatch': async ({ proposal }: { proposal: Obj }, ask) => void (await ask('POST', '/agent/watches', { ...proposal, quietHours: false })),
  'nexus.changeWatch': async ({ id, change }: { id: string; change: WatchChange }, ask) => void (await ask('PATCH', `/agent/watches/${seg(id)}`, change)),
  'nexus.deleteWatch': async ({ id }: { id: string }, ask) => void (await ask('DELETE', `/agent/watches/${seg(id)}`)),

  'nexus.inviteCode': async (_p, _ask, rest) => {
    const { handle, code, enabled, invitesLeft } = obj(await rest.get('/v1/referrals'))
    // The link admits nobody then.
    return enabled === false || invitesLeft === 0 ? null : (words(handle) ?? words(code) ?? null)
  },
  'nexus.children': async ({ session }: { session: string }, _ask, rest) => {
    const body = await rest.get(`/v1/agents/conversations/${seg(session)}/children`).catch((error: unknown) => {
      // A Gateway that does not follow what Nexus starts.
      if (error instanceof GatewayError && error.status === 404) return undefined
      throw error
    })
    return list(body, 'children').flatMap(({ id, takenOverAt }) => (str(id) ? [{ id: str(id), taken: !!day(takenOverAt) }] : []))
  },
  'nexus.takeOver': async ({ id, back }: { id: string; back?: boolean }, _ask, rest) => void (await rest.post(`/v1/sessions/${seg(id)}/${back ? 'hand-back' : 'take-over'}`, {})),

  'nexus.hold': async ({ id }: { id: string }, _ask, rest) => holdState(await rest.get(`/v1/connector-holds/${seg(id)}`)),
  'nexus.undoHold': async ({ id }: { id: string }, _ask, rest) => {
    try {
      return holdState(await rest.post(`/v1/connector-holds/${seg(id)}/cancel`, {}))
    } catch (error) {
      // Too late: it says how it ended.
      if (error instanceof GatewayError && error.code === 'hold_settled') return holdState(obj(obj(obj(obj(error.body).error).details).hold))
      throw error
    }
  },
}

export const handlers: RestHandlers = Object.fromEntries(
  Object.entries(calls).map(([name, run]) => [
    name,
    async (params: unknown, rest: Rest) => {
      try {
        return await run(params as never, askWith(rest), rest as Gateway)
      } catch (error) {
        if (error === OFF) return null
        throw error
      }
    },
  ]),
)
