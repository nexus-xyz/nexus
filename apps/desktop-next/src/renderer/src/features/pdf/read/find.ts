import { brokenAt, fold, glyphAtPlace, type PageIndex, placesIn } from './pageIndex'

// The matches of what is typed, over the pages read so far, in page order whatever order they come in.

export const SHORTEST = 2
export const MOST = 5_000
/** Letters on each side of a match in the list. */
const CONTEXT = 40

/** A match and its first and last glyphs in reading order. */
export interface Hit {
  page: number
  first: number
  last: number
  before: string
  found: string
  after: string
}

/** What is typed, as pages are searched for it. */
export function query(typed: string): string | undefined {
  const folded = fold(typed).split(/\s+/).filter(Boolean).join(' ')
  return folded.length >= SHORTEST ? folded : undefined
}

function tail(text: string) {
  if (text.length <= CONTEXT) return text.trimStart()
  const kept = text.slice(-CONTEXT)
  return `…${kept.slice(Math.max(kept.indexOf(' '), 0)).trimStart()}`
}
function head(text: string) {
  if (text.length <= CONTEXT) return text.trimEnd()
  const kept = text.slice(0, CONTEXT)
  const space = kept.lastIndexOf(' ')
  return `${(space > 0 ? kept.slice(0, space) : kept).trimEnd()}…`
}

/** Where `wanted` is in the page's text, and how long it is there. A word broken at a line end is joined without its
 * hyphen, also one that is written with it: "self-" over "interest" is found as "self-interest" too. */
function placesOf(index: PageIndex, wanted: string, most: number): [at: number, length: number][] {
  const places: [number, number][] = []
  const look = (words: string, fits: (at: number) => boolean = () => true) => {
    let found = 0
    for (let at = index.folded.indexOf(words); at >= 0 && found < most; at = index.folded.indexOf(words, at + words.length)) {
      if (!fits(at)) continue
      places.push([at, words.length])
      found++
    }
  }
  look(wanted)
  const before = places.length
  for (const { index: hyphen } of wanted.matchAll(/(?<=\p{L})-(?=\p{L})/gu)) look(wanted.slice(0, hyphen) + wanted.slice(hyphen + 1), (at) => brokenAt(index, at + hyphen))
  return places.length === before ? places : places.sort(([a], [b]) => a - b).slice(0, most)
}

export function findOn(page: number, index: PageIndex, wanted: string, most: number): Hit[] {
  const hits: Hit[] = []
  for (const [at, length] of placesOf(index, wanted, most)) {
    const [first, last] = placesIn(index, at, at + length)!
    const from = index.textStarts[first]!
    const found = index.text.slice(from, index.textStarts[last + 1] ?? index.text.length).trimEnd()
    hits.push({
      page,
      first: glyphAtPlace(index, first),
      last: glyphAtPlace(index, last),
      before: tail(index.text.slice(Math.max(0, from - 200), from)),
      found,
      after: head(index.text.slice(from + found.length, from + found.length + 200)),
    })
  }
  return hits
}

export interface Matches {
  hits: readonly Hit[]
  more: boolean
  /** The one shown, or -1. */
  current: number
  searched: Uint8Array
  left: number
  /** The page the search starts from: the first match shown is the first on it or after it. */
  from: number
}

export const noMatches = (pages: number, from: number): Matches => ({ hits: [], more: false, current: -1, searched: new Uint8Array(pages), left: pages, from: Math.min(Math.max(from, 0), Math.max(pages - 1, 0)) })

const firstFrom = (hits: readonly Hit[], page: number) => {
  let [low, high] = [0, hits.length]
  while (low < high) {
    const middle = (low + high) >> 1
    if (hits[middle]!.page < page) low = middle + 1
    else high = middle
  }
  return low
}

/** With the matches of more pages. The one to show first waits until every page before it is searched. */
export function withPages(matches: Matches, found: readonly { page: number; hits: Hit[] }[]): Matches {
  let { hits, more, current, left } = matches
  const searched = matches.searched.slice()
  const next = hits.slice()
  for (const one of found) {
    if (searched[one.page] !== 0) continue
    searched[one.page] = 1
    left--
    if (!one.hits.length || (more && one.page > next.at(-1)!.page)) continue
    const at = firstFrom(next, one.page)
    if (current >= at) current += one.hits.length
    next.splice(at, 0, ...one.hits)
    if (next.length > MOST) {
      next.length = MOST
      more = true
      current = Math.min(current, MOST - 1)
    }
  }
  hits = next
  if (current < 0) current = first(hits, searched, matches.from)
  return { ...matches, hits, more, current, searched, left }
}

function first(hits: readonly Hit[], searched: Uint8Array, from: number): number {
  const after = firstFrom(hits, from)
  const all = (start: number, end: number) => searched.subarray(start, end).every(Boolean)
  if (hits[after]) return all(from, hits[after].page + 1) ? after : -1
  if (!hits.length || !all(from, searched.length)) return -1
  return all(0, hits[0]!.page + 1) ? 0 : -1
}

/** The next match, or the one before, round at the ends. */
export function stepped(matches: Matches, by: 1 | -1): Matches {
  const count = matches.hits.length
  if (!count) return matches
  const start = matches.current >= 0 ? matches.current : firstFrom(matches.hits, matches.from) - (by > 0 ? 1 : 0)
  return { ...matches, current: (start + by + count) % count }
}

export const onPage = ({ hits }: Matches, page: number) => {
  const from = firstFrom(hits, page)
  return { from, hits: hits.slice(from, firstFrom(hits, page + 1)) }
}

/** "12 of 41", with "…" while pages are still to be read. */
export function countWords({ hits, more, current, left }: Matches): string {
  const going = left ? '…' : ''
  if (!hits.length) return left ? 'Searching…' : 'No matches'
  const total = `${hits.length.toLocaleString('en')}${more ? '+' : ''}`
  return `${current < 0 ? '' : `${(current + 1).toLocaleString('en')} of `}${total}${going}`
}
