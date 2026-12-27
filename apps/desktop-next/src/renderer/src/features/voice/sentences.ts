import { spokenText } from './spoken'

// An answer cut into sentences as it streams, so the voice says the first one while the rest is still written. A port
// of crates/nexus-desktop-voice/src/sentences.rs.
//
// A sentence ends at `.`, `!`, `?` or `…` (with any closing quote, bracket or emphasis) before a space, or at a line
// break. A stop inside a number (3.5), after an abbreviation, inside an address or inside code does not end one, nor
// does an ordered list's "1.". A code block or a table is one piece: the voice says where it is.

/** A sentence this long with no end yet is cut at its next clause mark. */
const LONG_CLAUSE = 200
/** Words that end with a stop that does not end the sentence. */
const ABBREVIATIONS = new Set('e.g i.e dr mr mrs ms prof sr jr st vs fig approx inc ltd cf al no'.split(' '))
const CLOSES = /[.!?…"'”’)\]*_]/

/** Cuts streamed Markdown into whole sentences (or blocks) as they complete. */
export class Splitter {
  #rest = ''

  /** Adds the next piece of the answer; answers the sentences it completed, as written. */
  push(delta: string): string[] {
    this.#rest += delta
    return this.#cut(false)
  }

  /** The answer ended: what is left is the last sentences. */
  finish = () => this.#cut(true)

  #cut(end: boolean): string[] {
    const out: string[] = []
    for (;;) {
      const at = nextEnd(this.#rest, end)
      if (at === undefined) return out
      const piece = this.#rest.slice(0, at).trim()
      if (piece) out.push(piece)
      this.#rest = this.#rest.slice(at)
    }
  }
}

export function split(text: string): string[] {
  const splitter = new Splitter()
  return [...splitter.push(text), ...splitter.finish()]
}

/** One cut sentence as the voice says it: no stray emphasis or code marks from a cut inside them. */
export const spokenIn = (piece: string, place: string) => spokenText(piece, place).replace(/[*`]|__/g, '').trim()

/** Where the first whole sentence or block of `text` ends. Undefined while it is not whole yet. */
function nextEnd(text: string, end: boolean): number | undefined {
  if (!text) return undefined
  const all = end ? text.length : undefined
  const at = text.indexOf('\n')
  const complete = at >= 0
  const line = complete ? text.slice(0, at) : text
  if (!line.trim()) return complete ? line.length + 1 : all
  const head = line.trimStart()
  if (/^(```|~~~)/.test(head)) return fenceEnd(text, head.slice(0, 3)) ?? all
  if (head.startsWith('|')) return tableEnd(text) ?? all
  const cut = proseEnd(line, complete)
  if (typeof cut === 'number') return cut
  return cut === undefined && complete ? line.length + 1 : all
}

function fenceEnd(text: string, fence: string): number | undefined {
  let at = text.indexOf('\n') + 1
  while (at > 0) {
    const end = text.indexOf('\n', at)
    if (end < 0) return undefined
    if (text.slice(at, end).trimStart().startsWith(fence)) return end + 1
    at = end + 1
  }
  return undefined
}

function tableEnd(text: string): number | undefined {
  let at = 0
  for (;;) {
    const end = text.indexOf('\n', at)
    if (end < 0) {
      // The last line is still coming: a row, or not yet known.
      const head = text.slice(at).trimStart()
      return head && !head.startsWith('|') ? at : undefined
    }
    if (!text.slice(at, end).trimStart().startsWith('|')) return at
    at = end + 1
  }
}

/** The first sentence end in one line of prose. `wait`: whether the last stop ends it shows with the next character. */
function proseEnd(line: string, complete: boolean): number | 'wait' | undefined {
  let code = false
  for (let at = 0; at < line.length; at++) {
    const char = line[at]!
    if (char === '`') code = !code
    if (code || char === '`') continue
    if (/[.!?…]/.test(char)) {
      let after = at + 1
      while (after < line.length && CLOSES.test(line[after]!)) after++
      if (after >= line.length) return complete ? undefined : 'wait'
      if (!/\s/.test(line[after]!)) continue
      if (char === '.' && !endsSentence(line.slice(0, at), line.slice(after), complete)) continue
      return after
    }
    if (/[;:,]/.test(char) && at >= LONG_CLAUSE && /\s/.test(line[at + 1] ?? '')) return at + 1
  }
  return undefined
}

function endsSentence(before: string, after: string, complete: boolean): boolean {
  // An ordered list's number.
  if (/^\d*$/.test(before.trim())) return false
  if (isAbbreviation(before.split(/[\s([*_"“]/).at(-1)!)) return false
  // A lower-case word after the stop goes on with the sentence ("approx. five").
  const next = after.trimStart()[0]
  return next === undefined ? complete : !/\p{Ll}/u.test(next)
}

function isAbbreviation(word: string): boolean {
  const lower = word.toLowerCase()
  if (ABBREVIATIONS.has(lower)) return true
  // An initial ("J.") or dotted letters ("U.S", "a.m").
  const parts = lower.split('.')
  return !!lower && parts.every((part) => /^\p{L}{1,2}$/u.test(part)) && (parts.length > 1 || lower.length === 1)
}
