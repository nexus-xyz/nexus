import { expect, it } from 'vitest'
import { rowsAhead, STEP_PX } from './ahead'

/** Rows of 100 px each, a screen of 800 px that starts at `top`. */
const rows = Array.from({ length: 200 }, (_, at) => ({ key: at, start: at * 100, end: (at + 1) * 100 }))
const keys = (from: number, to: number) => new Set(Array.from({ length: to - from + 1 }, (_, at) => from + at))
const view = (top: number, more: Partial<Parameters<typeof rowsAhead>[0]> = {}) => ({ rows, from: top / 100, to: top / 100 + 7, top, height: 800, above: 400, below: 400, up: false, there: new Set(), now: new Set(), ...more })

it('draws what is on the screen at once, however far the scroll went', () => {
  const { first, last } = rowsAhead(view(10_000))
  expect([first <= 100, last >= 107]).toEqual([true, true])
})

it('takes a few of the rows ahead in one frame, on the side that the scroll goes to first', () => {
  const up = rowsAhead(view(10_000, { up: true, above: 2_000, there: keys(100, 111) }))
  expect(up).toEqual({ first: 100 - STEP_PX / 100, last: 111, more: true })
  // Drawn again in the same frame it takes no more, and lets go of none.
  expect(rowsAhead(view(10_000, { up: true, above: 2_000, there: keys(100, 111), now: keys(up.first, up.last) }))).toEqual(up)
})

it('has all of them some frames later, and then asks for no more', () => {
  let [frames, at] = [0, rowsAhead(view(10_000, { up: true, above: 2_000 }))]
  for (; at.more && frames < 50; frames++) at = rowsAhead(view(10_000, { up: true, above: 2_000, there: keys(at.first, at.last) }))
  expect(at).toEqual({ first: 80, last: 111, more: false })
  expect(frames).toBeGreaterThan(2)
})

it('ends at the first and the last row', () => {
  expect(rowsAhead(view(0, { there: keys(0, 199) })).first).toBe(0)
  expect(rowsAhead(view(19_200, { there: keys(0, 199) })).last).toBe(199)
})
