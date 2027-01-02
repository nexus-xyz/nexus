import type { BotNews, BotsNews } from '@shared/botNews'
import { scopedStore } from './scope'

// The person's bots as the desktop app's host watches them (src/shared/botWatch.ts), also those that the sidebar does not
// show and while no window was open. Null: nothing watches here (a browser), and the page reads each bot itself.

export const useBotAttention = scopedStore<{ news: BotsNews | null; waiting: BotNews[] }>(() => ({ news: null, waiting: [] }))

/** Once the first draw is done: the host keeps the news, so nothing is lost meanwhile. */
export function startBotAttention() {
  requestIdleCallback(() => void import('./botAttentionLive').then((m) => m.listen()), { timeout: 3000 })
}

/** The bots that wait on the person. Empty where nothing watches. */
export const useBotsWaiting = () => useBotAttention((s) => s.waiting)
