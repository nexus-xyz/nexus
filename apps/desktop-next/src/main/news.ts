import type { News, SessionNews } from '@shared/news'
import { tell } from './host'

// The newest list of sessions the host process sent. The tray, the badge, notifications and quitting read it.

let news: News = { loaded: { local: false, cloud: false, nexus: false }, sessions: [] }
let scope: string | null = null
const listeners = new Set<(news: News) => void>()

export const sessions = () => news.sessions
export const onNews = (listener: (news: News) => void) => void listeners.add(listener)
export function takeNews(next: News) {
  news = next
  for (const listener of listeners) listener(news)
}

/** Who is signed in, or null. */
export const person = () => scope
export const setPerson = (next: string | null) => (scope = next)

/** This computer's sessions at work, without those that another one started. */
export const localAtWork = (all: readonly SessionNews[] = news.sessions) => all.filter(({ server, busy, child }) => server === 'local' && busy && !child)

/** A session's own choice goes before the setting. "Always" counts its background work and its subsessions too. */
export const holdsAwake = (all: readonly SessionNews[], keepAwake: boolean, own: Record<string, 'always' | 'never'>) =>
  all.some(({ id, server, busy, child, waiting }) => server === 'local' && (own[id] === 'always' ? busy || waiting > 0 : own[id] !== 'never' && keepAwake && busy && !child))

let counted: ((count: number | null) => void) | undefined
export const atWorkSaid = (count: number | null) => counted?.(count)
/** How many of this computer's agents work now, asked of the engine: the news is a moment behind. `sure`: it answered in time. If not, the count is what the news last said. */
export async function countAtWork(): Promise<{ count: number; sure: boolean }> {
  const count = await new Promise<number | null>((resolve) => {
    counted = resolve
    setTimeout(resolve, 2_500, null)
    tell({ kind: 'at-work' })
  })
  return { count: count ?? localAtWork().length, sure: count !== null }
}

let stopping: (() => void) | undefined
export const agentsStopped = () => stopping?.()
/** Ends when this computer's agents stopped, or after some seconds. */
export async function stopAgents() {
  await new Promise<void>((resolve) => {
    stopping = resolve
    setTimeout(resolve, 5_000)
    tell({ kind: 'stop-agents' })
  })
}
