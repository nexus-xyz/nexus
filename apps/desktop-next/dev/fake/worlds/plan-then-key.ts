import { session, text, turnEnd, turnStart, user } from '../data'
import type { World } from '../world'
import usual from './default'

// A plan that was used up in the middle of a turn: the organization's key took the session on, and the plan pays again.

const limit = 'Claude AI usage limit reached|1798560000'
const said = [
  user('Move the images to the new folder'),
  turnStart('tu_plan'),
  text('I moved the first 12 of 40.'),
  turnEnd('tu_plan', { status: 'error', durationMs: 42_000, error: limit }),
  { kind: 'notice', text: "Your organization's key pays until your Claude plan resets today at 3:00 PM." },
  user('Continue where you left off.'),
  turnStart('tu_key'),
  text('The other 28 are moved too, and every link points to the new folder.'),
  turnEnd('tu_key', { durationMs: 61_000 }),
  { kind: 'notice', text: 'Your Claude plan pays again.' },
  user('Now delete the old folder'),
  turnStart('tu_back'),
  text('It is gone.'),
  turnEnd('tu_back', { durationMs: 9_000 }),
]

export default {
  ...usual,
  local: { ...usual.local!, sessions: [...usual.local!.sessions, session('cs_key', 'Move the images', { project: 'pr_app', minutes: 1 }, said)] },
} satisfies World
