// Which rows of a transcript are in the page: those on the screen, and those near it. A fast scroll asks for many rows
// ahead of it at once. Drawn in one frame, that frame came late, so they come a few in each.

interface Row {
  key: unknown
  start: number
  end: number
}
interface View {
  rows: readonly (Row | undefined)[]
  /** The rows on the screen, by their number. */
  from: number
  to: number
  /** What the screen shows, in px. */
  top: number
  height: number
  /** How far rows are wanted above and below it. */
  above: number
  below: number
  /** Which way the scroll goes. */
  up: boolean
  /** The rows that were in the page as this frame began, and those of the last draw. */
  there: ReadonlySet<unknown>
  now: ReadonlySet<unknown>
}

/** So much of what is ahead of the screen comes into the page in one frame, in px. */
export const STEP_PX = 400

/** The first and the last row to draw, and whether more of them are wanted in the next frame. What is on the screen is always among them. */
export function rowsAhead({ rows, from, to, top, height, above, below, up, there, now }: View): { first: number; last: number; more: boolean } {
  let [first, last] = [from, to]
  let room = STEP_PX
  let more = false
  const fits = ({ key, start, end }: Row) => {
    if (there.has(key)) return true
    if (room <= 0 && !now.has(key)) return !(more = true)
    room -= end - start
    return true
  }
  const goUp = () => {
    for (let row = rows[first - 1]; row && row.end > top - above && fits(row); row = rows[first - 1]) first--
  }
  const goDown = () => {
    for (let row = rows[last + 1]; row && row.start < top + height + below && fits(row); row = rows[last + 1]) last++
  }
  // The side that it goes to first.
  for (const side of up ? [goUp, goDown] : [goDown, goUp]) side()
  return { first, last, more }
}
