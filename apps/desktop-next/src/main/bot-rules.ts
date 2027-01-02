import type { BotAsk, BotNews, BotsNews } from '@shared/botNews'
import type { NotifyPrefs } from '@shared/contract'
import { showHidden } from '@shared/links'
import { cut } from './notify-rules'

// What of the person's bots is worth a notification, and its words. Pure, so it is tested without a desktop.

export type BotMoment = { kind: 'botNeedsYou'; bot: BotNews; ask: BotAsk } | { kind: 'botFailed'; bot: BotNews }

/** Finds what changed between two lists of bots. What the first whole list holds is not news: the badge and the sidebar show it. */
export class BotMoments {
  #before = new Map<string, BotNews>()
  #known = false
  #person: string | null = null

  read(news: BotsNews, person: string | null): BotMoment[] {
    if (person !== this.#person) {
      this.#person = person
      this.#known = false
      this.#before.clear()
    }
    // Not read yet: what was known stays, and nothing is news.
    if (!news.loaded) return []
    const moments: BotMoment[] = []
    if (this.#known)
      for (const bot of news.bots) {
        const was = this.#before.get(bot.id)
        const told = new Set(was?.asks.map(({ id }) => id))
        for (const ask of bot.asks) if (!told.has(ask.id)) moments.push({ kind: 'botNeedsYou', bot, ask })
        if (bot.status === 'failed' && was && was.status !== 'failed' && was.status !== 'paused') moments.push({ kind: 'botFailed', bot })
      }
    this.#known = true
    this.#before = new Map(news.bots.map((bot) => [bot.id, bot]))
    return moments
  }

  /** Whether it still waits, as far as is known. */
  waits = (bot: string, ask: string) => !!this.#before.get(bot)?.asks.some(({ id }) => id === ask)
}

/** Whether the person wants to hear of it now. A muted bot still tells when it needs them. */
export function botWanted(moment: BotMoment, prefs: NotifyPrefs, now: number): boolean {
  if ((prefs.pausedUntil !== null && prefs.pausedUntil > now) || !prefs.bots) return false
  return moment.kind === 'botNeedsYou' ? prefs.needsYou : prefs.failed && !prefs.muted.includes(moment.bot.id)
}

export function botWords(moment: BotMoment): { title: string; body: string } {
  const { name, company, error } = moment.bot
  const said =
    moment.kind === 'botNeedsYou'
      ? cut(showHidden(moment.ask.summary), 200) || 'Needs your input'
      : error?.trim()
        ? cut(`Stopped: ${error}`, 160)
        : 'Its run failed'
  return { title: cut(name.trim() || 'Bot', 60), body: company ? `${said}\nCompany bot` : said }
}
