import { fixed, steps } from './lines'

// A page got a version from outside its draft (an agent wrote it, somebody restored one) while the draft had edits that
// no version holds. Both are kept: first by lines, and where the two touch, by characters. Where both changed the same
// characters, the person's stay; the other text is still in its own version.

/** The most changed parts that are lined up at once. */
const MOST = 1500

/** `[start, end)` of the base becomes `parts`. */
interface Change {
  start: number
  end: number
  parts: readonly string[]
}

/** The changes from `base` to `other`. Undefined: too many, and no part that stands once in both to hold on to. */
function changes(base: readonly string[], other: readonly string[]): Change[] | undefined {
  const ids = new Map<string, number>()
  const idOf = (part: string) => ids.get(part) ?? (ids.set(part, ids.size), ids.size - 1)
  const [a, b] = [base.map(idOf), other.map(idOf)]
  const whole = between(a, b, other, 0, a.length, 0, b.length)
  if (whole) return whole
  const holds = fixed(a, b)
  if (!holds.length) return undefined
  let [fromA, fromB] = [0, 0]
  return [...holds, [a.length, b.length] as const].flatMap(([toA, toB]) => {
    // A stretch that is still too different has changed whole.
    const found = between(a, b, other, fromA, toA, fromB, toB) ?? [{ start: fromA, end: toA, parts: other.slice(fromB, toB) }]
    ;[fromA, fromB] = [toA + 1, toB + 1]
    return found
  })
}

/** The changes from `a[fromA, toA)` to `b[fromB, toB)`. `other`: the parts behind `b`. */
function between(a: readonly number[], b: readonly number[], other: readonly string[], fromA: number, toA: number, fromB: number, toB: number): Change[] | undefined {
  while (fromA < toA && fromB < toB && a[fromA] === b[fromB]) [fromA, fromB] = [fromA + 1, fromB + 1]
  while (toA > fromA && toB > fromB && a[toA - 1] === b[toB - 1]) [toA, toB] = [toA - 1, toB - 1]
  if (fromA === toA && fromB === toB) return []
  if (fromA === toA || fromB === toB) return [{ start: fromA, end: toA, parts: other.slice(fromB, toB) }]
  const way = steps(a.slice(fromA, toA), b.slice(fromB, toB), MOST)
  if (!way) return undefined
  const found: { start: number; end: number; parts: string[] }[] = []
  let open: (typeof found)[number] | undefined
  for (const step of way) {
    if (step.is === 'same') {
      open = undefined
      continue
    }
    if (!open) found.push((open = { start: fromA + step.a, end: fromA + step.a, parts: [] }))
    if (step.is === 'del') open.end = fromA + step.a + 1
    else open.parts.push(other[fromB + step.b]!)
  }
  return found
}

function applied(base: readonly string[], all: readonly Change[], from: number, to: number): string {
  let text = ''
  let at = from
  for (const { start, end, parts } of all) {
    text += base.slice(at, start).join('') + parts.join('')
    at = end
  }
  return text + base.slice(at, to).join('')
}

/** `base` with both. Changes that overlap, or insert at one place, are a region that `settle` decides. */
function both(base: readonly string[], ours: readonly Change[], theirs: readonly Change[], settle: (base: string, ours: string, theirs: string) => string): string {
  const all = [...ours.map((change) => ({ change, mine: true })), ...theirs.map((change) => ({ change, mine: false }))].sort((x, y) => x.change.start - y.change.start || x.change.end - y.change.end)
  let text = ''
  let at = 0
  for (let next = 0; next < all.length; ) {
    const region = [all[next++]!]
    const { start } = region[0]!.change
    let { end } = region[0]!.change
    for (; next < all.length; next++) {
      const { change } = all[next]!
      if (!(change.start < end || change.start === start || (change.start === end && change.start === change.end))) break
      region.push(all[next]!)
      end = Math.max(end, change.end)
    }
    const side = (mine: boolean) => region.filter((one) => one.mine === mine).map((one) => one.change)
    const [mine, others] = [side(true), side(false)]
    const [a, b] = [applied(base, mine, start, end), applied(base, others, start, end)]
    text += base.slice(at, start).join('')
    text += !mine.length ? b : !others.length || a === b ? a : settle(base.slice(start, end).join(''), a, b)
    at = end
  }
  return text + base.slice(at).join('')
}

function byCharacters(base: string, ours: string, theirs: string): string {
  const parts = Array.from(base)
  const [mine, others] = [changes(parts, Array.from(ours)), changes(parts, Array.from(theirs))]
  return mine && others ? both(parts, mine, others, (_, kept) => kept) : ours
}

const linesOf = (text: string) => (text ? text.split(/(?<=\n)/) : [])

/** The draft and a version written beside it, both made from `base`, as one text. */
export function mergeText(base: string, ours: string, theirs: string): string {
  if (ours === base || ours === theirs) return theirs
  if (theirs === base) return ours
  const lines = linesOf(base)
  // With no line in common, all of it changed: what the two did is then settled by characters.
  const [mine, others] = [ours, theirs].map((text): Change[] => changes(lines, linesOf(text)) ?? [{ start: 0, end: lines.length, parts: linesOf(text) }]) as [Change[], Change[]]
  return both(lines, mine, others, byCharacters)
}
