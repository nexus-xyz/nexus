import { selectField } from '@/lib/selectField'
import { scopedStore } from '@/models/scope'

// Where the transcript should go: a find match, or a message the person picked.

export interface Target {
  /** The row's key. */
  key: string
  /** What to mark in it, and which of its matches is the one. */
  pattern?: RegExp
  /** What to mark when the row has no match of `pattern`. */
  otherwise?: RegExp
  nth?: number
  /** A new object each time, so the same place can be asked for again. */
  at: number
}
export interface FindOptions {
  cased?: boolean
  word?: boolean
  regex?: boolean
}

/** What the find bar looks for, as a pattern. Undefined: nothing typed, or an expression that is not one yet. */
export function patternOf(query: string, { cased, word, regex }: FindOptions = {}): RegExp | undefined {
  if (!query) return undefined
  query = query.normalize('NFC')
  const source = regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  try {
    return new RegExp(word ? `(?<![\\p{L}\\p{N}_])(?:${source})(?![\\p{L}\\p{N}_])` : source, cased ? 'gu' : 'giu')
  } catch {
    return undefined
  }
}

/** The words of a search over all sessions, any of them. */
export const anyOf = (words: string) => patternOf(words.trim().split(/\s+/).map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).filter(Boolean).join('|'), { regex: true })

export const useTarget = scopedStore<{ session?: string; target?: Target; finding: boolean; step?: { by: number; at: number } }>(() => ({ finding: false }))
/** F3 and Mod+G: opens find, or goes to the earlier (`1`) or later (`-1`) match. */
export const findStep = (by: number) => useTarget.setState(({ finding }) => (finding ? { step: { by, at: performance.now() } } : { finding: true, step: undefined }))
export const goTo = (session: string, key: string, more: Pick<Target, 'pattern' | 'otherwise' | 'nth'> = {}) => useTarget.setState({ session, target: { key, ...more, at: performance.now() } })
export const openFind = () => {
  useTarget.setState({ finding: true })
  selectField('Find in this session')
}
export const closeFind = () => useTarget.setState({ finding: false, target: undefined })

/** Marks what `pattern` finds in the text of `element`; the `nth` match stands out (tokens: ::highlight(find)). Answers whether it found any. */
export function mark(element: Element | null, pattern: RegExp | undefined, nth = 0): boolean {
  if (!('highlights' in CSS)) return false
  CSS.highlights.delete('find')
  CSS.highlights.delete('find-here')
  if (!element || !pattern) return false
  const ranges: Range[] = []
  const walk = document.createTreeWalker(element, NodeFilter.SHOW_TEXT)
  for (let node = walk.nextNode(); node; node = walk.nextNode()) {
    for (const found of node.textContent!.matchAll(pattern)) {
      if (!found[0]) continue
      const range = new Range()
      range.setStart(node, found.index)
      range.setEnd(node, found.index + found[0].length)
      ranges.push(range)
    }
  }
  if (!ranges.length) return false
  const here = ranges[Math.min(nth, ranges.length - 1)]!
  CSS.highlights.set('find', new Highlight(...ranges))
  CSS.highlights.set('find-here', new Highlight(here))
  here.startContainer.parentElement?.scrollIntoView({ block: 'nearest' })
  return true
}

export type Jump = 'previous' | 'next' | 'top' | 'end'
const transcripts = new Map<string, (to: Jump) => void>()
/** The last jump the person asked for. One that waits for older messages is over once they asked for another. */
let latest = 0
/** The transcript of `session` says how it moves. Answers what takes that back. */
export function onJump(session: string, move: (to: Jump) => void) {
  transcripts.set(session, move)
  return () => void (transcripts.get(session) === move && transcripts.delete(session))
}
export const jump = (session: string, to: Jump) => {
  latest++
  transcripts.get(session)?.(to)
}
/** Answers what goes on with a jump, once what it goes to is here: unless the person moved the view themselves. */
export function later(session: string, to: Jump): () => void {
  const now = latest
  // The transcript has to draw them first.
  return () => void setTimeout(() => latest === now && transcripts.get(session)?.(to), 60)
}
/** The person moved the view by hand. */
export const moved = () => void latest++

/** When find stands on the row `key`, what it is found by: a closed row opens to show it. */
export const useFoundAt = (key: string) => useTarget((s) => (s.target?.key === key && s.target.pattern ? s.target.at : undefined))
