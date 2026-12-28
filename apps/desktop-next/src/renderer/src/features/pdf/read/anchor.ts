import type { Lead } from './pageIndex'
import { broken, startsLower } from './text'

// How a passage is found again: where it was, then by its exact words, then by words that are nearly them. The rules and
// the numbers are the GPUI app's (nexus #2796, pdf_anchor.rs), and so is the form kept, so that a note opens in either app.

/** Letters kept on each side of a passage. */
const CONTEXT = 32
/** A longer passage is found by its head and its tail, each half of this. */
const LONG = 256
/** A shorter quote is only found as it is: a near match of a few letters is usually another word. */
const SHORTEST_NEAR = 12
const PIECE = 6
/** A piece found in more places says too little. */
const SEEDS = 64
const WINDOWS = 400
/** Looked through whole when no piece is found: about two pages. */
const AROUND = 6_000
const HEADS = 8

/** As kept: words folded, and `start` in bytes of UTF-8 of the page's folded text. */
export interface TextAnchor {
  quote: { exact: string; prefix: string; suffix: string }
  position: { page: number; start: number }
}
/** A page, from 1, and a letter of its folded text. */
export type Place = readonly [page: number, at: number]
export interface Located {
  start: Place
  end: Place
  found: 'position' | 'quote' | 'near'
  errors: number
}
export interface Leaf {
  text: string
  lead: Lead
}

const bytes = new TextEncoder()
const bytesOf = (text: string) => bytes.encode(text).length
/** The letter that byte `at` of `text` is in. */
function letterAt(text: string, at: number): number {
  let [byte, n] = [0, 0]
  while (n < text.length && byte < at) {
    const code = text.codePointAt(n)!
    byte += code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4
    n += code < 0x10000 ? 1 : 2
  }
  return n
}

/** The text of a file, or of the pages from `first` on: each folded, joined by a space, and a word whole that a page's end broke. */
export class DocText {
  text = ''
  private readonly starts: number[] = []
  private readonly ends: number[] = []
  /** How long each page's own text is, whatever joining a word made of its end. */
  private readonly lengths: number[] = []

  constructor(
    leaves: Iterable<Leaf | undefined>,
    readonly first = 1,
  ) {
    /** The page whose broken word no page went on with yet. */
    let open: number | undefined
    let n = 0
    for (const leaf of leaves) {
      if (n > 0) {
        const from = open ?? (broken(this.text) ? n - 1 : undefined)
        open = undefined
        const lead = leaf?.lead
        if (from !== undefined && lead?.kind === 'word' && startsLower(lead.word)) {
          const at = this.ends[from]! - 1
          if (lead.first && from + 1 === n) {
            this.text = this.text.slice(0, at)
            this.ends[from] = at
          } else {
            this.text = `${this.text.slice(0, at)}${lead.word}${this.text.slice(at + 1)} `
            this.ends[from] = at + lead.word.length
            for (let later = from + 1; later < n; later++) {
              this.starts[later]! += lead.word.length - 1
              this.ends[later]! += lead.word.length - 1
            }
          }
        } else {
          if (from !== undefined && lead?.kind === 'nothing') open = from
          this.text += ' '
        }
      }
      this.starts.push(this.text.length)
      this.text += leaf?.text ?? ''
      this.ends.push(this.text.length)
      this.lengths.push(leaf?.text.length ?? 0)
      n++
    }
  }

  page(page: number): string {
    const n = page - this.first
    return n in this.starts ? this.text.slice(this.starts[n], this.ends[n]) : ''
  }
  private at([page, at]: Place): number | undefined {
    const n = page - this.first
    return n in this.starts && at <= this.ends[n]! - this.starts[n]! ? this.starts[n]! + at : undefined
  }
  private place(at: number): Place {
    let n = this.starts.length - 1
    while (n > 0 && this.starts[n]! > at) n--
    return [n + this.first, at - this.starts[n]!]
  }
  /** A passage that ends a page ends on that page. */
  private placeEnd(at: number): Place {
    const [page, before] = this.place(Math.max(at - 1, 0))
    return [page, before + (at > 0 ? 1 : 0)]
  }

  /** Of the passage from a letter to just before another. */
  anchor(start: Place, end: Place): TextAnchor | undefined {
    const from = this.at(start)
    // To the end of a page is to where its text now ends.
    const to = this.at(end[1] === this.lengths[end[0] - this.first] ? [end[0], this.page(end[0]).length] : end)
    if (from === undefined || to === undefined || from >= to) return
    const [page, at] = this.place(from)
    const whole = (n: number, by: -1 | 1) => (/[\udc00-\udfff]/.test(this.text[n] ?? '') ? n + by : n)
    return {
      quote: { exact: this.text.slice(from, to), prefix: this.text.slice(whole(Math.max(from - CONTEXT, 0), 1), from), suffix: this.text.slice(to, whole(to + CONTEXT, -1)) },
      position: { page, start: bytesOf(this.page(page).slice(0, at)) },
    }
  }

  /** The part of each page's own folded text that a passage covers. */
  pagesOf({ start, end }: Located): { page: number; from: number; to: number }[] {
    const parts = []
    for (let page = start[0]; page <= end[0]; page++) {
      const long = this.lengths[page - this.first]!
      const from = page === start[0] ? Math.min(start[1], long) : 0
      const to = page === end[0] && end[1] < this.page(page).length ? Math.min(end[1], long) : long
      if (from < to) parts.push({ page, from, to })
    }
    return parts
  }

  /** `how`: only where it was, by its exact words anywhere, or by nearly them too. None is an orphan: it is kept, and shown without a place. */
  locate(anchor: TextAnchor, how: 'position' | 'exact' | 'near' = 'near'): Located | undefined {
    // One kept before words were made whole at a page's end ("gener- alize") is looked for as it reads now.
    const exact = anchor.quote.exact.replace(/(\p{L})[-\u2010\u00ad] /gu, '$1').replace(/(\p{L})[-\u2010\u00ad]+$/u, '$1')
    if (exact !== anchor.quote.exact && exact) {
      const least = how === 'near' ? 'exact' : how
      const found = this.find(anchor, least) ?? this.find({ ...anchor, quote: { ...anchor.quote, exact } }, least)
      if (found) return found
    }
    return this.find(anchor, how)
  }

  private find({ quote, position }: TextAnchor, how: 'position' | 'exact' | 'near'): Located | undefined {
    const { exact } = quote
    if (!exact || !this.text.trim()) return
    const n = position.page - this.first
    const expected = this.at([position.page, letterAt(this.page(position.page), position.start)]) ?? this.starts[n] ?? 0
    const found = (from: number, to: number, how: Located['found'], errors = 0): Located => ({ start: this.place(from), end: this.placeEnd(to), found: how, errors })
    if (this.text.startsWith(exact, expected)) return found(expected, expected + exact.length, 'position')
    if (how === 'position') return
    let best: { at: number; context: number; far: number } | undefined
    for (let at = this.text.indexOf(exact); at >= 0; at = this.text.indexOf(exact, at + 1)) {
      const context = sameBefore(this.text, at, quote.prefix) + sameAfter(this.text, at + exact.length, quote.suffix)
      const far = Math.abs(at - expected)
      if (!best || context > best.context || (context === best.context && far < best.far)) best = { at, context, far }
    }
    if (best) return found(best.at, best.at + exact.length, 'quote')
    if (how === 'exact') return
    const match = exact.length > LONG ? this.nearLong(quote, expected) : near(this.text, exact, quote.prefix, quote.suffix, expected)[0]
    return match && found(match.from, match.to, 'near', match.errors)
  }

  /** The best places of a long passage's head, each with its tail where its length puts it. */
  private nearLong({ exact, prefix, suffix }: TextAnchor['quote'], expected: number): Match | undefined {
    const half = LONG / 2
    const slack = mostErrors(exact.length)
    let best: Match | undefined
    for (const head of near(this.text, exact.slice(0, half), prefix, '', expected).slice(0, HEADS)) {
      const end = head.from + exact.length
      const at = Math.min(Math.max(end - half - slack, 0), this.text.length)
      const tail = within(exact.slice(-half), this.text.slice(at, end + slack), mostErrors(half))
      if (!tail) continue
      const to = at + tail.to
      const score = head.score + 50 * (1 - tail.errors / half) + 20 * alike(suffix, this.text.slice(to, to + suffix.length))
      if (!best || score > best.score) best = { score, from: head.from, to, errors: head.errors + tail.errors }
    }
    return best
  }
}

interface Match {
  score: number
  from: number
  to: number
  errors: number
}

const mostErrors = (length: number) => (length < SHORTEST_NEAR ? 0 : Math.floor(length / 4))

function sameBefore(text: string, at: number, prefix: string) {
  let n = 0
  while (n < prefix.length && n < at && text[at - 1 - n] === prefix[prefix.length - 1 - n]) n++
  return n
}
function sameAfter(text: string, at: number, suffix: string) {
  let n = 0
  while (n < suffix.length && text[at + n] === suffix[n]) n++
  return n
}

/** The near matches of `pattern`, best first. The weights are Hypothesis's: the quote, then what is around it, then where it was. */
function near(text: string, pattern: string, prefix: string, suffix: string, expected: number): Match[] {
  const most = mostErrors(pattern.length)
  if (!most) return []
  const look = (windows: readonly (readonly [number, number])[]) =>
    windows.flatMap(([start, stop]): Match[] => {
      const found = within(pattern, text.slice(start, stop), most)
      if (!found) return []
      const [from, to] = [start + found.from, start + found.to]
      const score =
        50 * (1 - found.errors / pattern.length) + 20 * alike(prefix, text.slice(Math.max(from - prefix.length, 0), from)) + 20 * alike(suffix, text.slice(to, to + suffix.length)) + 2 * (1 - Math.abs(from - expected) / Math.max(text.length, 1))
      return [{ score, from, to, errors: found.errors }]
    })
  let found = look(windowsOf(text, pattern, most, expected))
  // Changes all over the quote leave no piece of it whole.
  if (!found.length) found = look([[Math.max(expected - AROUND, 0), expected + AROUND]])
  return found.sort((a, b) => b.score - a.score)
}

/** Where a near match can be: around each place that has one of its pieces whole. */
function windowsOf(text: string, pattern: string, most: number, expected: number): [number, number][] {
  const count = Math.max(Math.min(most + 1, Math.floor(pattern.length / PIECE)), 1)
  const starts: number[] = []
  for (let n = 0; n < count; n++) {
    const from = Math.floor((n * pattern.length) / count)
    const piece = pattern.slice(from, Math.floor(((n + 1) * pattern.length) / count))
    if (piece.trim().length < 3) continue
    const places: number[] = []
    for (let at = text.indexOf(piece); at >= 0 && places.length <= SEEDS; at = text.indexOf(piece, at + piece.length)) places.push(at)
    if (places.length <= SEEDS) starts.push(...places.map((at) => Math.max(at - from, 0)))
  }
  // Those of one place are one window. Two places stay two: each window gives only its best.
  const places: [number, number][] = []
  for (const at of starts.sort((a, b) => a - b)) {
    const last = places.at(-1)
    if (last && at - last[0] <= most) last[1] = at
    else places.push([at, at])
  }
  return places
    .sort((a, b) => Math.abs(a[0] - expected) - Math.abs(b[0] - expected))
    .slice(0, WINDOWS)
    .map(([first, last]) => [Math.max(first - most, 0), last + pattern.length + most])
}

/** The part of `text` that is the least changes from all of `pattern` (Sellers), when that is at most `most`. */
function within(pattern: string, text: string, most: number): { from: number; to: number; errors: number } | undefined {
  const size = text.length + 1
  let [cost, start, nextCost, nextStart] = [new Int32Array(size), Int32Array.from({ length: size }, (_, n) => n), new Int32Array(size), new Int32Array(size)]
  for (let i = 0; i < pattern.length; i++) {
    const letter = pattern.charCodeAt(i)
    nextCost[0] = i + 1
    nextStart[0] = 0
    for (let j = 1; j < size; j++) {
      let least = cost[j - 1]! + (text.charCodeAt(j - 1) === letter ? 0 : 1)
      let from = start[j - 1]!
      if (cost[j]! + 1 < least) [least, from] = [cost[j]! + 1, start[j]!]
      if (nextCost[j - 1]! + 1 < least) [least, from] = [nextCost[j - 1]! + 1, nextStart[j - 1]!]
      nextCost[j] = least
      nextStart[j] = from
    }
    ;[cost, nextCost, start, nextStart] = [nextCost, cost, nextStart, start]
  }
  let to = 1
  for (let j = 2; j < size; j++) if (cost[j]! < cost[to]!) to = j
  return size > 1 && cost[to]! <= most ? { from: start[to]!, to, errors: cost[to]! } : undefined
}

/** How many letters to change, add or drop. */
export function distance(a: string, b: string): number {
  const row = Int32Array.from({ length: b.length + 1 }, (_, n) => n)
  for (let i = 0; i < a.length; i++) {
    let before = row[0]!
    row[0] = i + 1
    for (let j = 0; j < b.length; j++) {
      const above = row[j + 1]!
      row[j + 1] = Math.min(before + (a[i] === b[j] ? 0 : 1), above + 1, row[j]! + 1)
      before = above
    }
  }
  return row[b.length]!
}
const alike = (a: string, b: string) => (a ? 1 - distance(a, b) / Math.max(a.length, b.length) : 1)
