import type { BotsNews } from '@shared/botNews'
import { BotWatch, restReads } from '@shared/botWatch'
import type { Rest } from '@shared/rest/api'
import bots from '@shared/rest/bots'

// The made-up page (`dev:web`): the bots are watched as the desktop app's host watches them, from the made-up Gateway.
// It starts once the page is idle, so the first load stays as the app's.

let watch: BotWatch | undefined

export function botsSample(rest: Rest, tell: (news: BotsNews) => void) {
  if (watch) return
  watch = new BotWatch(tell)
  watch.turnTo(restReads((method, params) => bots[method]!(params, rest)))
}
