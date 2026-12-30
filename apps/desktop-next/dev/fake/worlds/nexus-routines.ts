import type { World } from '../world'
import { ago } from '../data'
import many from './nexus-many'

// Nexus does two things for the person at set times. One of them failed the last time.

const nexus = (many as World & { rest: { nexus: object } }).rest.nexus
const DAYS = ['mon', 'tue', 'wed', 'thu', 'fri']
const routines = [
  {
    routine: { id: 'r2', title: 'Summarize what my PRs need', prompt: 'summarize what my PRs need', said: 'every weekday at 9, summarize what my PRs need', schedule: { at: '09:00', days: DAYS, timezone: 'UTC' }, nextRunAt: ago(-60 * 20), paused: false, since: ago(60 * 24 * 6) },
    runs: [
      { at: ago(60 * 4), outcome: 'done', asks: 1, text: 'Two of your pull requests need you:\n\n- **#482 Move the guides to one page:** Kim left one comment about the redirects\n- **#479 Faster search:** the `search` check fails since last night\n\nI wrote an answer to Kim. It goes out once you say yes.' },
      { at: ago(60 * 28), outcome: 'nothing' },
      { at: ago(60 * 52), outcome: 'failed', error: 'GitHub did not answer.' },
    ],
  },
  { routine: { id: 'r3', title: 'List new customer emails about billing', prompt: 'list new customer emails about billing', said: 'every 3 hours list new customer emails about billing', schedule: { everySeconds: 10_800, timezone: 'UTC' }, nextRunAt: ago(-70), paused: false, since: ago(60 * 24 * 2) }, runs: [{ at: ago(110), outcome: 'failed', error: 'Gmail is not connected any more.' }] },
]

export default { ...many, rest: { ...(many as World).rest, nexus: { ...nexus, routines } } } satisfies World
