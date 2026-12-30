import type { FakeBots } from '../routes/bots'
import { ago } from '../data'
import type { World } from '../world'
import bots from './bots'

// One bot runs on its person's Claude plan, and a run of it waits for their computer.

const rest = bots.rest!.bots as FakeBots
export default {
  ...bots,
  rest: {
    bots: {
      ...rest,
      onPlan: true,
      bots: rest.bots!.map((bot) => (bot.id === 'bot_docs' ? { ...bot, pays: 'plan' } : bot)),
      runs: { ...rest.runs, bot_docs: [{ id: 'brun_waits', status: 'queued', attempt: 0, queuedAt: ago(4), message: 'Check the quick start', source: 'chat', sessions: [], spendMicros: 0, reason: { code: 'waiting_for_computer' } }] },
    },
  },
} satisfies World
