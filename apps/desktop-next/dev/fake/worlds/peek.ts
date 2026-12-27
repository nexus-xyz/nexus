import type { World } from '../world'
import chat from './conversation'

/** A session whose hover card is full: background work and a pull request. */
export default {
  ...chat,
  local: {
    ...chat.local,
    sessions: chat.local.sessions.map((one) =>
      one.row.id === 'cs_left' ? { ...one, row: { ...one.row, details: { status: 'idle' as const, provider: 'subscription:claude:own', costUsd: 0, pullRequest: 'https://github.com/acme/website/pull/42' } } } : one,
    ),
  },
} satisfies World
