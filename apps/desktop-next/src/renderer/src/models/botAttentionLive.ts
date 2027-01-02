import { type BotNews, type BotsNews, botsWaiting } from '@shared/botNews'
import { call, on } from '@/services/platform'
import { queryClient } from '@/services/query'
import { useBotAttention } from './botAttention'
import { onScopeReset, samePerson } from './scope'

// What the host says of the bots, into ./botAttention.ts. A page without a host hears null, and nothing more.

/** What changed of a bot: its runs are read again at once, so its row and its page say the same as the news. */
const changed = (was: BotNews | undefined, now: BotNews) => !was || was.status !== now.status || was.asks.map(({ id }) => id).join() !== now.asks.map(({ id }) => id).join()

export function take(news: BotsNews) {
  const before = useBotAttention.getState().news
  useBotAttention.setState({ news, waiting: botsWaiting(news) })
  if (!before?.loaded) return
  for (const bot of news.bots) if (changed(before.bots.find(({ id }) => id === bot.id), bot)) void queryClient.invalidateQueries({ queryKey: ['bot-runs', bot.id] })
}

function read() {
  const same = samePerson()
  void call('host.bots').then((news) => news && same() && take(news), () => {})
}

export function listen() {
  on('host.bots', take)
  onScopeReset(read)
  read()
}
