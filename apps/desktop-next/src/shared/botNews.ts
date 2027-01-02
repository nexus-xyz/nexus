import type { BotStatus } from './botStatus'

// What the host knows of the person's bots, also while no window is open: for notifications, the badge, the tray and
// the sidebar's "Needs input". The host reads it from Gateway (src/shared/botWatch.ts).

/** Something that waits on the person. `id` stays the same for as long as it waits. */
export interface BotAsk {
  id: string
  kind: 'decision' | 'proposal'
  /** One line for people. Written by the bot or by Gateway: plain text. */
  summary: string
}

export interface BotNews {
  id: string
  name: string
  /** Its mark, as Gateway names it (features/bots/Facet.tsx). */
  avatar: string
  company: boolean
  status: BotStatus
  /** What waits on the person, the oldest first. */
  asks: BotAsk[]
  /** Why its newest run failed, where Gateway said. */
  error: string | null
}

export interface BotsNews {
  /** The whole list is here: a bot that is missing is gone, and one that comes is new. False until the first read. */
  loaded: boolean
  bots: BotNews[]
}

export const NO_BOTS: BotsNews = { loaded: false, bots: [] }

/** The bots that wait on the person. */
export const botsWaiting = (news: BotsNews) => news.bots.filter(({ asks }) => asks.length > 0)

/** The key of a bot where a session's id goes: the window that shows it, and its notification. */
export const botKey = (bot: string) => `bot:${bot}`
