import type { AgentAccount } from '../../../src/shared/nexus-kit/protocol/types'
import { access, agents, at, one } from '../accounts'
import { session, text, turnEnd, turnStart, user } from '../data'
import type { World } from '../world'

// A plan that was used up in the middle of a turn, in an organization with a key of its own: a session that waits, one
// that the person put on the key, and one whose plan pays again.

export const account: AgentAccount = { id: '', state: 'signedIn', email: 'ana@acme.com', plan: 'Claude Max', starts: true, limitsAt: at(-0.05), limits: [{ label: 'Session', usedPercent: 100, resetsAt: at(2.4) }, { label: 'Weekly', usedPercent: 62, resetsAt: at(74) }] }
const allowed = access(true, false)
const claude = allowed.agents.find(({ agent }) => agent === 'claude')!
claude.routes = [{ route: 'gateway', available: true, access: 'byok' }, claude.routes[1]!]

const limit = 'Claude AI usage limit reached|1798560000'
const stopped = [user('Move the images to the new folder'), turnStart('tu_plan'), text('I moved the first 12 of 40.'), turnEnd('tu_plan', { status: 'error', durationMs: 42_000, error: limit })]
const onKey = [
  ...stopped,
  { kind: 'notice', text: "Your organization's key pays until your Claude plan resets today at 3:40 PM." },
  user('Continue where you left off.'),
  turnStart('tu_key'),
  text('The other 28 are moved too, and every link points to the new folder.'),
  turnEnd('tu_key', { durationMs: 61_000 }),
]
const back = [...onKey, { kind: 'notice', text: 'Your Claude plan pays again.' }, user('Now delete the old folder'), turnStart('tu_back'), text('It is gone.'), turnEnd('tu_back', { durationMs: 9_000 })]

const details = { status: 'idle', costUsd: 0.42, provider: 'subscription:claude:own', account: '' }
const row = { project: 'pr_app', minutes: 1, model: 'claude-opus-5-6' }

export default {
  ...one,
  ownKey: true,
  nexusGoesOn: true,
  rest: { ...one.rest, agents: allowed },
  local: {
    ...one.local!,
    agents: agents([account], []),
    sessions: [
      session('cs_waits', 'Move the images', { ...row, limited: { resetsAt: at(2.4), scheduled: true }, details }, stopped),
      session('cs_key', 'Move the pictures', { ...row, details: { ...details, provider: 'nexus', planPaysFrom: at(2.4) } }, onKey),
      session('cs_back', 'Move the logos', { ...row, details }, back),
      ...one.local!.sessions!,
    ],
  },
} satisfies World
