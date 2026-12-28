import type { World } from '../world'
import chat from './conversation'

// The organization's budget for the month has nothing left.

export default {
  ...chat,
  rest: { budget: { usd: 400, person: 100, own: {}, managers: [] } },
} satisfies World
