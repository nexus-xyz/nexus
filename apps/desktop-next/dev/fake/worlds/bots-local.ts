import type { FakeBots } from '../routes/bots'
import type { World } from '../world'
import bots from './bots'

// A server that runs local bots' conversations, and a bot whose turns run on its owner's computer.

const was = bots.rest.bots as FakeBots
export default {
  ...bots,
  rest: {
    ...bots.rest,
    features: { bots: true, localBotConversation: true },
    bots: { ...was, bots: (was.bots ?? []).map((bot) => (bot.id === 'bot_triage' ? { ...bot, runsOn: 'local', pays: 'plan' } : bot)) } satisfies FakeBots,
  },
} satisfies World
