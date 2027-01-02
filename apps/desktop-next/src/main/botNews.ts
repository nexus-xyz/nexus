import { type BotsNews, NO_BOTS } from '@shared/botNews'

// The newest news of the person's bots that the host process sent. Notifications, the badge and the tray read it.

let news: BotsNews = NO_BOTS
const listeners = new Set<(news: BotsNews) => void>()

export const botNews = () => news
export const onBots = (listener: (news: BotsNews) => void) => void listeners.add(listener)
export function takeBots(next: BotsNews) {
  news = next
  for (const listener of listeners) listener(news)
}
