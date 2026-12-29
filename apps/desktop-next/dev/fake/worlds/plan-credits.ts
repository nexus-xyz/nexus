import { agents, at, one } from '../accounts'
import { session, text, turnEnd, turnStart, user } from '../data'
import type { World } from '../world'
import day, { account } from './plan-then-key'

// A plan that is used up, on an account with paid credits: a session that was cut, one whose answer was whole, and one
// that the person let go on with the credits.

const limited = { resetsAt: at(2.4), scheduled: true, credits: true }
const details = { status: 'idle', costUsd: 0.42, provider: 'subscription:claude:own', account: '' }
const row = { project: 'pr_app', minutes: 1, model: 'claude-opus-5-6' }
const cut = [user('Move the images to the new folder'), turnStart('tu_plan'), text('I moved the first 12 of 40.'), turnEnd('tu_plan', { status: 'error', durationMs: 42_000, error: 'Claude AI usage limit reached|1798560000' })]
const whole = [user('Move the logos to the new folder'), turnStart('tu_whole'), text('All 8 logos are in the new folder, and every link points there.'), turnEnd('tu_whole', { durationMs: 38_000 })]
const paid = [...cut, { kind: 'notice', text: 'Your Claude usage credits pay until your Claude plan resets today at 3:40 PM.' }, user('Continue where you left off.'), turnStart('tu_paid'), text('The other 28 are moved too, and every link points to the new folder.'), turnEnd('tu_paid', { durationMs: 61_000 })]

export default {
  ...one,
  local: {
    ...day.local,
    agents: agents([account], []),
    sessions: [
      session('cs_cut', 'Move the images', { ...row, limited, lastTurn: { state: 'failed' }, details }, cut),
      session('cs_whole', 'Move the logos', { ...row, limited, lastTurn: { state: 'done' }, details }, whole),
      session('cs_paid', 'Move the pictures', { ...row, details: { ...details, planCreditsUntil: at(2.4) } }, paid),
    ],
  },
} satisfies World
