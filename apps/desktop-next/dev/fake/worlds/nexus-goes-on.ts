import { access, agents, at, one } from '../accounts'
import { session, text, turnEnd, turnStart, user } from '../data'
import type { World } from '../world'
import { account } from './plan-then-key'

// A plan that is used up, in an organization with no provider key of its own: a session that waits, one that Nexus's own
// agent goes on with, and one that Claude Code has again.

const details = { status: 'idle', costUsd: 0.42, provider: 'subscription:claude:own', account: '' }
const row = { project: 'pr_app', minutes: 1, model: 'claude-opus-5-6' }
const limited = { resetsAt: at(2.4), scheduled: true }
const cut = [user('Move the images to the new folder'), turnStart('tu_plan'), text('I moved the first 12 of 40.'), turnEnd('tu_plan', { status: 'error', durationMs: 42_000, error: 'Claude AI usage limit reached|1798560000' })]
const on = [
  ...cut,
  { kind: 'agentSwitched', from: 'claude', to: 'nexus', text: 'Nexus goes on with this on credits until your Claude plan resets today at 3:40 PM.' },
  user('Continue where you left off.'),
  turnStart('tu_nexus'),
  text('The other 28 are moved too, and every link points to the new folder.'),
  turnEnd('tu_nexus', { durationMs: 61_000 }),
]
const back = [...on, { kind: 'agentSwitched', from: 'nexus', to: 'claude', text: 'Your Claude plan pays again, and Claude Code goes on from here.' }, user('Now delete the old folder'), turnStart('tu_back'), text('It is gone.'), turnEnd('tu_back', { durationMs: 9_000 })]

// The organization has no key, so no other maker's agent runs through Nexus.
const rules = access(true, false)
for (const { routes } of rules.agents) Object.assign(routes[0]!, { available: false, access: 'none' })
const MODELS = ['anthropic/claude-opus-5.6', 'anthropic/claude-sonnet-5.6', 'openai/gpt-5.4']
const start = one.local!.start as { choices: { agent: string[]; model: Record<string, string[]> } }
const { choices } = start

export default {
  ...one,
  nexusGoesOn: true,
  rest: { ...one.rest, agents: rules, budget: { usd: 900, person: 400, own: {}, managers: [] } },
  local: {
    ...one.local!,
    start: { ...start, choices: { ...choices, agent: [...choices.agent, 'nexus'], model: { ...choices.model, nexus: MODELS } } },
    agents: agents([account], []),
    sessions: [
      session('cs_waits', 'Move the images', { ...row, limited, details }, cut),
      session('cs_credits', 'Move the icons', { ...row, limited: { ...limited, credits: true }, lastTurn: { state: 'failed' }, details }, cut),
      session('cs_nexus', 'Move the pictures', { ...row, agent: 'nexus', model: 'anthropic/claude-opus-5.6', details: { ...details, provider: 'nexus', planPaysFrom: at(2.4), planAgent: 'claude' } }, on),
      session('cs_back', 'Move the logos', { ...row, details }, back),
      ...one.local!.sessions!,
    ],
  },
} satisfies World
