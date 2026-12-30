// The shortest way from one text to another, by lines (Myers), and how two such ways become one (./mergeText.ts).

type Step = { is: 'same' | 'add' | 'del'; a: number; b: number }

/** The fewest steps from `a` to `b`, or undefined when it takes more than `limit`. */
export function steps(a: readonly number[], b: readonly number[], limit: number): Step[] | undefined {
  const [n, m] = [a.length, b.length]
  const max = Math.min(n + m, limit)
  const mid = max + 1
  const far = new Int32Array(2 * max + 3)
  const rounds: Int32Array[] = []
  for (let d = 0; d <= max; d++) {
    // As it was before this round, for the diagonals -d - 1 to d + 1: that is all the way back reads.
    rounds.push(far.slice(mid - d - 1, mid + d + 2))
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && far[mid + k - 1]! < far[mid + k + 1]!) ? far[mid + k + 1]! : far[mid + k - 1]! + 1
      while (x < n && x - k < m && a[x] === b[x - k]) x++
      far[mid + k] = x
      if (x >= n && x - k >= m) return back(rounds, n, m)
    }
  }
  return undefined
}

function back(rounds: readonly Int32Array[], n: number, m: number): Step[] {
  const found: Step[] = []
  let [x, y] = [n, m]
  for (let d = rounds.length - 1; d >= 0; d--) {
    const at = (k: number) => rounds[d]![k + d + 1] ?? 0
    const k = x - y
    const from = k === -d || (k !== d && at(k - 1) < at(k + 1)) ? k + 1 : k - 1
    const [toX, toY] = [at(from), at(from) - from]
    while (x > toX && y > toY) found.push({ is: 'same', a: --x, b: --y })
    if (d > 0) found.push(x === toX ? { is: 'add', a: x, b: y - 1 } : { is: 'del', a: x - 1, b: y })
    ;[x, y] = [toX, toY]
  }
  return found.reverse()
}

/**
 * The lines that stand once in `a` and once in `b`, as pairs of places, in the longest run that keeps both orders. Two
 * texts too different for `steps` are lined up on these.
 */
export function fixed(a: readonly number[], b: readonly number[]): [a: number, b: number][] {
  const once = (ids: readonly number[]) => {
    const seen = new Map<number, number>()
    ids.forEach((id, at) => seen.set(id, seen.has(id) ? -1 : at))
    return seen
  }
  const inB = once(b)
  const pairs = [...once(a)].flatMap(([id, at]): [number, number][] => (at >= 0 && (inB.get(id) ?? -1) >= 0 ? [[at, inB.get(id)!]] : [])).sort((x, y) => x[0] - y[0])
  // The longest rising run of places in `b`: `ends[n]` is the pair that best ends a run of n + 1.
  const ends: number[] = []
  const before = pairs.map(([, place], at) => {
    let low = 0
    let high = ends.length
    while (low < high) {
      const half = (low + high) >> 1
      if (pairs[ends[half]!]![1] < place) low = half + 1
      else high = half
    }
    ends[low] = at
    return low ? ends[low - 1]! : -1
  })
  const run: [number, number][] = []
  for (let at = ends.at(-1) ?? -1; at >= 0; at = before[at]!) run.push(pairs[at]!)
  return run.reverse()
}
