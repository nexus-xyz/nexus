import type * as Y from 'yjs'
import { mergeText } from './mergeText'

/** How the shared draft holds a page, and gives it back. The page on the website holds each format the same way. */
export interface Content {
  /** Fills an empty document from a version's source: the same bytes in every editor. */
  seed(doc: Y.Doc, source: string): void
  /** The source again. Two documents that say the same give the same letters. */
  read(doc: Y.Doc): string
  /** Makes the document say `next`, as if a person did it. */
  write(doc: Y.Doc, next: string): void
  /** What was made of `base` here, and what was made of it elsewhere, as one. Where both changed the same, `ours` stays. */
  merge(base: string, ours: string, theirs: string): string
  /** A source as `read` would write it, for a format that others may write in another way. What is only written another way is no edit. */
  tidy?(source: string): string
}

/** A page that is text. */
export const asText: Content = {
  seed: (doc, source) => doc.getText('source').insert(0, source),
  read: (doc) => doc.getText('source').toString(),
  write: (doc, next) => {
    const text = doc.getText('source')
    const now = text.toString()
    if (now === next) return
    let from = 0
    while (from < now.length && now[from] === next[from]) from++
    let end = 0
    while (end < Math.min(now.length, next.length) - from && now[now.length - 1 - end] === next[next.length - 1 - end]) end++
    doc.transact(() => {
      text.delete(from, now.length - end - from)
      text.insert(from, next.slice(from, next.length - end))
    })
  },
  merge: mergeText,
}
