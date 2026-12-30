import { shifted, stored, type Mention } from './mentions'

/** Show every recipient before sending. Keep the same selection metadata as individual mentions. */
export function insertGroup(text: string, from: number, caret: number, spans: readonly Mention[], people: readonly { actor: string; handle: string }[], me: string) {
  const existing = stored(text, spans)
  const seen = new Set([me])
  const added: Mention[] = []
  let prefix = text.slice(0, from)
  for (const { actor, handle } of people) {
    if (!handle || seen.has(actor) || existing.includes(`@[${actor}]`)) continue
    seen.add(actor)
    added.push({ at: prefix.length, name: '@' + handle, actor })
    prefix += '@' + handle + ' '
  }
  if (!added.length) return
  const next = prefix + text.slice(caret)
  const mentions = [...shifted(text, next, spans), ...added]
  if (next.length > 10_000 || stored(next, mentions).trim().length > 10_000) throw new Error('Too many mentions')
  return { text: next, mentions, caret: prefix.length }
}
