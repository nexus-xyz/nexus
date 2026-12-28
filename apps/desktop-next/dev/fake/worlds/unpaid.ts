import type { World } from '../world'
import chat from './conversation'

// Chats, with Nexus out of credits for the organization's next call.

export default {
  ...chat,
  rest: { pay: { nexusPays: { pays: false, reason: 'credits_out' } } },
} satisfies World
