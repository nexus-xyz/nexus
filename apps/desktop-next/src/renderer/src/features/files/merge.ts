import { differing } from './lines'

// The person's words and what changed on disk, put together line by line (GPUI file_view/merge.rs).

interface Hunk {
  from: number
  to: number
  lines: string[]
}

/** What `other` changed, as runs of the base's lines and what stands there instead. */
const changes = (base: string[], other: string[]): Hunk[] => differing(base, other).map(({ fromA, toA, fromB, toB }) => ({ from: fromA, to: toA, lines: other.slice(fromB, toB) }))

const same = (a: string[], b: string[]) => a.length === b.length && a.every((line, i) => line === b[i])
const touches = (a: Hunk, b: Hunk) => a.from <= b.to && b.from <= a.to

export interface Merged {
  /** Both changes. Lines that both touched differently stand between conflict marks. */
  text: string
  clash: boolean
}

export function merge(base: string, mine: string, theirs: string): Merged {
  const old = base.split('\n')
  const hunks = [
    ...changes(old, mine.split('\n')).map((hunk) => ({ ...hunk, mine: true })),
    ...changes(old, theirs.split('\n')).map((hunk) => ({ ...hunk, mine: false })),
  ].sort((a, b) => a.from - b.from || a.to - b.to)
  const out: string[] = []
  let at = 0
  let clash = false
  for (let i = 0; i < hunks.length; ) {
    // The hunks that overlap or touch make one region.
    const region = [hunks[i]!]
    const { from } = hunks[i]!
    let { to } = hunks[i]!
    for (i++; i < hunks.length && touches({ from, to, lines: [] }, hunks[i]!); i++) {
      region.push(hunks[i]!)
      to = Math.max(to, hunks[i]!.to)
    }
    out.push(...old.slice(at, from))
    at = to
    const side = (mine: boolean) => {
      const lines: string[] = []
      let done = from
      for (const hunk of region.filter((one) => one.mine === mine)) {
        lines.push(...old.slice(done, hunk.from), ...hunk.lines)
        done = hunk.to
      }
      return [...lines, ...old.slice(done, to)]
    }
    const [ours, disk] = [side(true), side(false)]
    if (region.every((one) => one.mine) || same(ours, disk)) out.push(...ours)
    else if (region.every((one) => !one.mine)) out.push(...disk)
    else {
      clash = true
      out.push('<<<<<<< yours', ...ours, '=======', ...disk, '>>>>>>> on disk')
    }
  }
  out.push(...old.slice(at))
  return { text: out.join('\n'), clash }
}
