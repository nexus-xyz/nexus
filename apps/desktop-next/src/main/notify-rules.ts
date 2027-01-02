import type { NotifyPrefs } from '@shared/contract'
import { showHidden } from '@shared/links'
import type { SessionNews } from '@shared/news'

// What is worth a notification, and its words. Pure, so it is tested without a desktop.

export type Moment =
  | { kind: 'needsYou'; session: SessionNews; prompt: string; summary: string; asks?: 'approval' | 'question' | 'plan'; allow?: boolean }
  | { kind: 'finished'; session: SessionNews; took: number | null }
  | { kind: 'failed'; session: SessionNews }

/** What happened between two lists. `since`: when each session started to work. */
export function momentsBetween(before: ReadonlyMap<string, SessionNews>, after: readonly SessionNews[], since: ReadonlyMap<string, number>, now: number): Moment[] {
  const moments: Moment[] = []
  for (const session of after) {
    const was = before.get(session.id)
    if (session.archived) continue
    const known = new Set(was?.prompts.map(({ id }) => id))
    // A helper's question also needs the person. Its end does not concern them: the session that started it goes on.
    for (const { id, summary, kind, allow } of session.prompts) if (!known.has(id)) moments.push({ kind: 'needsYou', session, prompt: id, summary, asks: kind, allow })
    if (!was || session.child || !was.busy || session.busy || session.waiting > 0 || session.settling || session.stopped) continue
    const started = since.get(session.id)
    moments.push(session.failed ? { kind: 'failed', session } : { kind: 'finished', session, took: started === undefined ? null : now - started })
  }
  return moments
}

/** Whether a session of this server tells anything now. Not known: it counts as one of this computer. */
export const hears = (prefs: NotifyPrefs, server: SessionNews['server'] | undefined, now: number) =>
  !(prefs.pausedUntil !== null && prefs.pausedUntil > now) && prefs.sessions && ((server !== 'cloud' && server !== 'nexus') || prefs.servers)

/** Whether the person wants to hear of it now. */
export function wanted({ kind, session }: Moment, prefs: NotifyPrefs, now: number): boolean {
  return hears(prefs, session.server, now) && prefs[kind] && (kind === 'needsYou' || !prefs.muted.includes(session.id))
}

export const cut = (text: string, most: number) => {
  const chars = [...text.replace(/\s+/g, ' ').trim()]
  return chars.length > most ? `${chars.slice(0, most - 1).join('').trimEnd()}…` : chars.join('')
}
export function duration(ms: number): string {
  const seconds = Math.round(ms / 1000)
  if (seconds < 60) return `${seconds} s`
  const minutes = Math.floor(seconds / 60)
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h${minutes % 60 ? ` ${minutes % 60} min` : ''}`
}

/** The buttons under a notification. A click on the notification itself always opens the session. */
export function buttons(moment: Moment): ('allow' | 'open' | 'answer' | 'review' | 'mute')[] {
  if (moment.kind !== 'needsYou') return ['mute']
  if (moment.asks === 'question') return ['answer']
  if (moment.asks === 'plan') return ['review']
  return moment.allow ? ['allow', 'open'] : ['open']
}

export function words(moment: Moment): { title: string; body: string } {
  const { title, project, by } = moment.session
  const said =
      moment.kind === 'needsYou'
        ? cut(showHidden(moment.summary), 200) || 'Needs your answer'
        : moment.kind === 'failed'
          ? moment.session.error?.trim()
            ? cut(`Stopped: ${moment.session.error}`, 160)
            : 'Stopped with an error'
          : moment.took !== null && moment.took >= 1000
            ? `Finished after ${duration(moment.took)}`
            : 'Finished'
  const name = title.trim() || 'Untitled session'
  return { title: project ? `${cut(name, 60)} · ${cut(project, 30)}` : cut(name, 60), body: by ? `${said}\n${by}` : said }
}
