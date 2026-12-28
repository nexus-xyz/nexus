import { core } from '@/services/core'

/** The words in the fake's sessions, as the engine finds them: one place for each session, its last. */
export async function searchSample(query: string) {
  const words = query.toLowerCase()
  const { rows } = await core('local').call('listSessions', {})
  const found = await Promise.all(
    rows.map(async ({ id }) => {
      const hits: { session: string; seq: number; snippet: string }[] = []
      for (let after = 0, head = 1; after < head; ) {
        const page = await core('local').call('listSessionEvents', { session: id, after })
        for (const { seq, event } of page.events) {
          const text = event.kind === 'user' || event.kind === 'text' ? String(event.text).replace(/\s+/g, ' ') : ''
          const at = text.toLowerCase().indexOf(words)
          if (at >= 0) hits.push({ session: id, seq, snippet: text.slice(Math.max(0, at - 20), at + 40) })
        }
        head = page.head
        after = page.events.at(-1)?.seq ?? head
      }
      return hits.slice(-1)
    }),
  )
  return found.flat()
}
