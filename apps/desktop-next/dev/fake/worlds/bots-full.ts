import type { FakeBots } from '../routes/bots'
import type { World } from '../world'
import bots from './bots'

// The bots, and every run by hand refused: the hour is full.

const rest = bots.rest!.bots as FakeBots
export default { ...bots, rest: { bots: { ...rest, refuse: { ...rest.refuse, 'POST /v1/bots/:bot/runs': { status: 429, code: 'bot_quota', message: 'the bot used its 20 runs for the hour' } } } } } satisfies World
