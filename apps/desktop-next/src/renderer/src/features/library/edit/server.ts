import { call } from '@/services/platform'
import type { DraftEvent } from '@shared/rest/pageDraft'
import type { DraftServer } from './draft'

/** The draft of the page `id` on the Nexus server. `shown`: readers see newer text now. */
export const draftServer = (id: string, shown: () => void): DraftServer => ({
  read: () => call('pageDraft.read', { id }),
  post: (body) => call('pageDraft.post', { id, body }),
  latest: () => call('pageDraft.latest', { id }),
  source: (version) => call('pageDraft.source', { id, version }),
  save: (content, base) => call('pageDraft.save', { id, content, base }),
  preview: (content, base) => call('pageDraft.preview', { id, content, base }).then(shown),
})

/** Between two tries to listen, when the last one failed or was over at once. */
const AGAIN = 3_000

/** Follows the page's stream until `signal`. `hears`: whether it tells of changes now. */
export async function listen(id: string, on: { events(events: readonly DraftEvent[]): void; hears(yes: boolean): void }, signal: AbortSignal): Promise<void> {
  const ear = crypto.randomUUID()
  signal.addEventListener('abort', () => void call('pageDraft.hush', { ear }).catch(() => {}), { once: true })
  while (!signal.aborted) {
    const began = Date.now()
    const { events, ended } = await call('pageDraft.hear', { id, ear }).catch(() => ({ events: [], ended: true }))
    if (signal.aborted) return
    on.hears(!ended)
    if (events.length) on.events(events)
    if (ended && Date.now() - began < AGAIN) await new Promise((go) => setTimeout(go, AGAIN))
  }
}
