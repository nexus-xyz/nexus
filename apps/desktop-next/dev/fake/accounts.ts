import type { AgentAccount, AgentStatus, Choice } from '../../src/shared/nexus-kit/protocol/types'
import { session, text, turn, turnEnd, turnStart, user } from './data'
import { start, type World } from './world'
import day from './worlds/default'

// The worlds of the model picker: the same day, with no plan connected, one, or four.

const HOUR = 3_600_000
export const at = (hours: number) => new Date(Date.now() + hours * HOUR).toISOString()
const left = (session: number, weekly: number) => [
  { label: 'Session', usedPercent: 100 - session, resetsAt: at(2.4) },
  { label: 'Weekly', usedPercent: 100 - weekly, resetsAt: at(74) },
]
const on = (id: string, email: string, plan: string, limits: AgentAccount['limits'], more: Partial<AgentAccount> = {}): AgentAccount => ({ id, state: 'signedIn', email, plan, limits, limitsAt: at(-0.05), ...more })
const out: AgentAccount = { id: '', state: 'signedOut', starts: true }

const agent = (id: string, name: string, plan: string, accounts: AgentAccount[]): AgentStatus => ({ agent: id, name, plan, install: { state: 'installed' }, checkedAt: at(-0.05), accounts, switchesAccounts: id === 'claude', can: ['signIn', 'addAccount', 'startOn', 'signOut', 'switchAccounts', 'useReset', id === 'codex' ? 'deviceCode' : 'moveSession'] }) as AgentStatus
export const agents = (claude: AgentAccount[], codex: AgentAccount[]) => [
  agent('claude', 'Claude Code', 'Claude', claude.length ? claude : [out]),
  agent('codex', 'Codex', 'ChatGPT', codex.length ? codex : [out]),
  { agent: 'opencode', name: 'OpenCode', install: { state: 'installed' }, checkedAt: at(-0.05) } as AgentStatus,
]

const MODELS = {
  claude: ['claude-fable-5-2', 'claude-opus-5-6', 'claude-sonnet-5-6', 'claude-haiku-5-5', 'claude-opus-5-1', 'claude-sonnet-5-1', 'claude-haiku-4-5'],
  codex: ['gpt-5.4', 'gpt-5.4-codex', 'gpt-5.2'],
  opencode: ['kimi-k3', 'glm-5.1'],
} satisfies Record<string, Choice['value'][]>

export const access = (claude: boolean, codex: boolean, allowed = true) => ({
  agentSubscriptions: allowed,
  agents: [
    ['claude', 'Claude Code', 'Claude', claude],
    ['codex', 'Codex', 'ChatGPT', codex],
    ['opencode', 'OpenCode', 'OpenCode', false],
  ].map(([id, name, plan, has]) => ({
    agent: id,
    name,
    install: '',
    route: id === 'claude' && has ? 'subscription' : 'gateway',
    from: 'preference',
    routes: [{ route: 'gateway', available: true, access: 'nexus' }, { route: 'subscription', available: has, plan }],
  })),
})

const start2 = () => {
  const known = start(['pr_app', 'pr_api'])
  return { ...known, choices: { ...known.choices, agent: Object.keys(MODELS), model: MODELS, effort: ['low', 'medium', 'high', 'xhigh', 'max'], mode: ['default', 'acceptEdits', 'plan', 'auto', 'bypassPermissions'] } }
}
const make = (claude: AgentAccount[], codex: AgentAccount[], sessions: NonNullable<World['local']>['sessions'] = [], allowed = true): World => ({
  ...day,
  cloud: { orgs: day.cloud.orgs, start: start([]) },
  local: { ...day.local, start: start2(), agents: agents(claude, codex), sessions: [...sessions, ...day.local.sessions] },
  rest: { agentsHere: ['claude', 'codex'], agents: access(!!claude.length, !!codex.length, allowed) },
})

/** One agent is not on this computer, and one does not answer. */
export const missing = make([], [])
missing.local!.agents = [
  ...agents([], []).slice(0, 1),
  { ...agents([], [])[1]!, install: { state: 'missing', command: 'npm i -g @openai/codex' } },
  { agent: 'opencode', name: 'OpenCode', install: { state: 'missing', command: 'npm i -g opencode-ai' }, checkedAt: at(-0.05) },
  { agent: 'grok', name: 'Grok', install: { state: 'installed', version: '0.9.1', problem: 'It needs Node 22 or newer.' }, checkedAt: at(-0.05) },
]

export const work = on('', 'ana@acme.com', 'Claude Max', left(62, 38), { starts: true })
const said = turn('Tidy the footer', text('It is one row now.'))
export const none = make([], [])
export const one = make([work], [])
export const four = make(
  [work, on('a_2', 'ana@personal.dev', 'Claude Pro', left(100, 9), { skipped: true })],
  [on('', 'ana@acme.com', 'ChatGPT Business', left(81, 70), { starts: true }), on('a_3', 'ana@personal.dev', 'ChatGPT Plus', left(0, 44), { resets: { available: 2, expiresAt: at(130) } })],
  [
    session('cs_plan', 'Tidy the footer', { project: 'pr_app', minutes: 3, mode: 'bypassPermissions', details: { status: 'idle', costUsd: 0.42, provider: 'subscription:claude:own', account: '' } }, said),
    session('cs_codex', 'Name the colours', { project: 'pr_app', minutes: 4, agent: 'codex', model: 'gpt-5.4', details: { status: 'idle', costUsd: 0.42, provider: 'subscription:codex:own', account: '' } }, said),
  ],
)
/** Little is left of the plan's week. */
export const low = make([on('', 'ana@acme.com', 'Claude Max', left(62, 6), { starts: true })], [], [
  session('cs_low', 'Tidy the footer', { project: 'pr_app', minutes: 3, details: { status: 'idle', costUsd: 0.42, provider: 'subscription:claude:own', account: '' } }, said),
])
const dry = on('', 'ana@acme.com', 'Claude Max', left(0, 38), { starts: true })
const stopped = (id: string, title: string, minutes: number, more: object = {}) => session(id, title, { project: 'pr_app', minutes, limited: { resetsAt: at(2.4), scheduled: false }, details: { status: 'idle', costUsd: 0, provider: 'subscription:claude:own', account: '' }, ...more }, said)
/** The plan that a session runs on is used up: one other account has something left. */
export const limit = make([dry, on('a_2', 'ana@personal.dev', 'Claude Pro', left(100, 64))], [], [
  stopped('cs_limit', 'Tidy the footer', 3),
  stopped('cs_waits', 'Bake the images', 4, { background: { waits: false, waiting: 0, running: 1, work: [] } }),
])
/** The same with the switch near a limit off: the session waits. */
export const limitOff: World = make([dry, on('a_2', 'ana@personal.dev', 'Claude Pro', left(100, 64)), on('a_4', 'ana@studio.dev', 'Claude Max', left(70, 22))], [], [
  session('cs_limit', 'Tidy the footer', { project: 'pr_app', minutes: 3, limited: { resetsAt: at(2.4), scheduled: false }, details: { status: 'idle', costUsd: 0, provider: 'subscription:claude:own', account: '' } }, [...said, user('Now the header'), turnStart('tu_limit'), turnEnd('tu_limit', { status: 'error', durationMs: 900, error: 'Claude AI usage limit reached|1792605600' })]),
])
limitOff.local!.agents = limitOff.local!.agents!.map((one) => (one.agent === 'claude' ? { ...one, switchesAccounts: false } : one))
/** Two others. */
export const limits = make([dry, on('a_2', 'ana@personal.dev', 'Claude Pro', left(100, 64)), on('a_4', 'ana@studio.dev', 'Claude Max', left(70, 22))], [], [stopped('cs_limit', 'Tidy the footer', 3)])
const stay = (id: string, title: string, minutes: number) => session(id, title, { project: 'pr_app', minutes, lastTurn: { state: 'done' }, details: { status: 'idle', costUsd: 0.42, provider: 'subscription:claude:own', account: '' } }, said)
/** The engine moves them by itself, with the next message. */
export const leaves: World = { ...make([work, on('a_2', 'ana@personal.dev', 'Claude Pro', left(100, 64))], [], [stay('cs_leaves', 'Tidy the footer', 3)]), leaves: { cs_leaves: 'a_2' } }
/** The same on an engine that says nothing of it, and forgets on the way back (models/sessions/ranOn.ts). */
export const leavesOld: World = { ...leaves, lacks: ['sharedMemory'] }
/** And what it was on is used up. */
export const leavesSpent: World = { ...make([dry, on('a_2', 'ana@personal.dev', 'Claude Pro', left(100, 64))], [], [stay('cs_leaves', 'Tidy the footer', 3)]), leaves: { cs_leaves: 'a_2' }, lacks: ['sharedMemory'] }
/** The account that was picked is signed out as the session starts. */
export const gone: World = { ...leaves, accountGoes: true }
/** An engine that takes no account with a start: a pick changes where all new sessions start. */
export const unnamed: World = { ...leaves, lacks: ['planAccount', 'sharedMemory'] }
/** The organization allows no plans of its people. */
export const off = make([work], [], [], false)
const ofModel = (rest: number) => ({ label: 'Weekly · Fable', models: ['fable'], usedPercent: 100 - rest, resetsAt: at(74) })
/** Six accounts: a lot left, all, a little, a limit of one model, a used-up window and a used-up week. */
export const six = make(
  [work, on('a_2', 'bo@acme.com', 'Claude Pro', left(100, 100)), on('a_3', 'cy@acme.com', 'Claude Max', left(12, 64)), on('a_4', 'di.with.a.long.name@studio-somewhere.dev', 'Claude Max', [...left(89, 38), ofModel(8)]), on('a_5', 'ed@acme.com', 'Claude Pro', left(0, 38))],
  [on('', 'ana@acme.com', 'ChatGPT Business', left(100, 0), { starts: true })],
)
/** What nobody has numbers for: an API key, numbers from this morning, and an account without any. */
export const odd = make(
  [work, on('a_2', 'old@acme.com', 'Claude Pro', left(64, 38), { limitsAt: at(-3) }), { id: 'a_3', state: 'apiKey' }, on('a_4', 'none@acme.com', 'Claude Pro', undefined)],
  [on('', 'week@acme.com', 'ChatGPT Plus', left(0, 44).slice(1), { starts: true })],
)
/** Two Claude accounts and one of ChatGPT. One is nearly used up, and one model has a week of its own. */
export const three = make(
  [on('', 'ana@acme.com', 'Claude Max', [...left(62, 38), ofModel(71)], { starts: true }), on('a_2', 'ana@personal.dev', 'Claude Pro', left(88, 6))],
  [on('', 'ana@acme.com', 'ChatGPT Business', left(81, 70), { starts: true })],
)
/** What a page of accounts must say in words: used up with a reset to use, an old reading, a reading that failed, none at all, and one that is read now. */
export const states = make(
  [
    work,
    on('a_2', 'bo@acme.com', 'Claude Pro', left(0, 44), { resets: { available: 1, expiresAt: at(130) } }),
    on('a_3', 'cy@acme.com', 'Claude Pro', [{ label: 'Weekly', usedPercent: 62, resetsAt: at(74) }], { limitsAt: at(-2.2) }),
    on('a_4', 'di@acme.com', 'Claude Max', undefined, { limitsAt: undefined, problem: 'Claude did not answer.' }),
    on('a_5', 'ed@acme.com', 'Claude Pro', undefined),
  ],
  [on('', 'ana@acme.com', 'ChatGPT Business', undefined, { starts: true, limitsAt: undefined })],
)
states.local!.agents = states.local!.agents!.map((one) => (one.agent === 'codex' ? { ...one, checking: true } : one))
