import { expect, test } from 'vitest'
import { fit, hit, inView, markers, pan, rows, scrollbar, span, stack, ticks, tiles, time, visible, zoom } from './geometry'

test('zoom anchors the frame under the pointer and fit reaches both ends', () => {
  const base = fit(360, 108000)
  const middle = zoom(base, 128, 135)
  expect(hit(middle, 135)).toBe(hit(base, 135))
  expect(hit(zoom(middle, 2, 61), 61)).toBe(hit(middle, 61))
  expect(zoom(middle, 1 / 200, 60)).toEqual(base)
  expect(hit(base, -20)).toBe(0)
  expect(hit(base, 360)).toBe(107999)
  expect(span(9, 3)).toEqual({ from: 3, to: 10 })
  expect(span(0, 0)).toEqual({ from: 0, to: 1 })
})

test('clips touching an edge are excluded and a long sound keeps its source offset', () => {
  const view = zoom(fit(400, 400), 4, 200)
  const clips = [{ from: 0, to: 150 }, { from: 250, to: 251 }, { from: 100, to: 300 }]
  expect(visible(view, clips)).toEqual([{ clip: clips[2], left: 600, width: 400, offset: 0.25, fraction: 0.5 }])
})

test('a filmstrip and its ruler cost the same for six seconds and an hour', () => {
  for (const duration of [180, 108000, 1000000]) {
    for (const factor of [1, 10, 10000]) {
      const view = zoom(fit(720, duration), factor, 312)
      const cells = tiles(view)
      expect(cells.length).toBeLessThanOrEqual(11)
      expect(cells[0]!.left).toBeLessThanOrEqual(view.left)
      expect(cells.at(-1)!.left + cells.at(-1)!.width).toBeGreaterThanOrEqual(view.left + 719.99)
      expect(ticks(view, 29.97).length).toBeLessThanOrEqual(12)
    }
  }
})

test('elapsed time matches notes, including fractional rates and hours', () => {
  expect(time(180, 30)).toBe('0:06.0')
  expect(time(111702, 30)).toBe('1:02:03.4')
  expect(time(29, 29.97)).toBe('0:01.0')
  expect(time(30, 29.97)).toBe('0:01.0')
  expect(time(1800, 30)).toBe('1:00.0')
  expect(time(108000, 30, false)).toBe('1:00:00')
})

test('markers stay with the composition and move inside a shorter cut without changing the original', () => {
  const original = { id: 'a', revision: 'old', composition: 'Title', from: 180, to: 210, state: 'done' as const, area: null, element: null, text: 'Hold' }
  const current = { ...original, id: 'b', revision: 'new', from: 60, to: null }
  expect(markers([original, current, { ...original, composition: 'Other' }], 'Title', 90)).toEqual([
    { ...original, from: 89, to: 90 }, current,
  ])
  expect(original.from).toBe(180)
})

test('cells use the aspect ratio while scene boundaries stay exact even when scrolled', () => {
  const scenes = [{ from: 0, to: 130 }, { from: 130, to: 300 }]
  const wide = fit(300, 300)
  expect(tiles(wide, { width: 16, height: 9 }).map(({ frame, width }) => [frame, width])).toEqual([[0, 114], [114, 114], [228, 72]])
  expect(visible(wide, scenes).map(({ left, width }) => [left, width])).toEqual([[0, 130], [130, 170]])
  const narrow = { ...wide, left: 172, width: 35 }
  expect(tiles(narrow, { width: 9, height: 16 }).map(({ frame }) => frame)).toEqual([144, 180])
  expect(visible(narrow, scenes).map(({ clip }) => clip)).toEqual([scenes[1]])
})

test('overlapping sounds take three lanes, count overflow and reuse lanes at a cut', () => {
  const sounds = [0, 1, 2, 3, 4, 10].map((from) => ({ from, to: from + 10 }))
  const { lanes, extra } = stack(sounds.toReversed())
  expect(lanes.map((lane) => lane.map((clip) => clip.from))).toEqual([[0, 10], [1], [2]])
  expect(extra.map((clip) => clip.from)).toEqual([3, 4])
})

test('edge scrubbing pans in bounded steps, and thumb travel reaches the final frame', () => {
  const view = zoom(fit(360, 108000), 100, 180)
  expect(pan(view, 23)).toBe(view.left - 12)
  expect(pan(view, 24)).toBe(view.left)
  expect(pan(view, 340)).toBe(view.left + 12)
  expect(pan({ ...view, left: 0 }, -40)).toBe(0)
  const thumb = scrollbar(view)
  expect(thumb.move(0)).toBeCloseTo(view.left)
  expect(thumb.move(360)).toBeCloseTo(35640)
  expect(thumb.move(-360)).toBe(0)
})

test('5,000 overlapping scenes share nine images at 960 pixels', () => {
  const scenes = Array.from({ length: 5000 }, () => ({ from: 0, to: 1000000 }))
  const view = fit(960, 1000000)
  const cells = tiles(view, { width: 1920, height: 1080 })
  const labels = visible(view, scenes)
  expect(cells).toHaveLength(9)
  expect(new Set(cells.map(({ frame }) => frame)).size).toBe(9)
  expect(labels).toHaveLength(5000)
})

const clip = (id: string, from: number, to: number, layer?: number) => ({ id, from, to, ...(layer !== undefined && { layer }) })
const shape = (clips: ReturnType<typeof clip>[]) => rows(clips).placed.map((one) => `${one.clip.id}:${one.row}`)

test('clips that only touch or stand apart share one row', () => {
  expect(shape([clip('b', 90, 180), clip('a', 0, 90), clip('c', 200, 300)])).toEqual(['a:0', 'b:0', 'c:0'])
  expect(rows([]).count).toBe(1)
})

test('an overlapping clip goes above by the film track order, whatever order the list has', () => {
  const film = [clip('title', 0, 90, 0), clip('shape', 30, 180, 1), clip('picture', 90, 180, 0)]
  for (const list of [film, film.toReversed(), [film[1]!, film[2]!, film[0]!]]) {
    expect(shape(list)).toEqual(['title:0', 'shape:1', 'picture:0'])
    expect(rows(list).count).toBe(2)
  }
})

test('without layers, and on one layer, the nearer clip is the higher one', () => {
  expect(shape([clip('late', 30, 60), clip('early', 0, 40)])).toEqual(['early:1', 'late:0'])
  expect(shape([clip('late', 30, 60, 2), clip('early', 0, 40, 2)])).toEqual(['early:0', 'late:1'])
  // One clip over all of them sits above the highest one that it overlaps.
  expect(shape([clip('a', 0, 10, 0), clip('b', 5, 15, 1), clip('c', 20, 30, 0), clip('top', 0, 30, 2)])).toEqual(['a:0', 'top:2', 'b:1', 'c:0'])
})

test('two hundred clips that all overlap get a row each, quickly', () => {
  const many = Array.from({ length: 200 }, (_, i) => clip(String(i), i, 1000 + i))
  const from = performance.now()
  expect(rows(many).count).toBe(200)
  expect(performance.now() - from).toBeLessThan(100)
})

test('only the rows in view are drawn, with one more on each side', () => {
  // Five rows of 32 in a box of 80: at the bottom, at the top and scrolled past the end.
  expect(inView(5, 80, 80, 32)).toEqual({ low: -1, high: 3 })
  expect(inView(5, 0, 80, 32)).toEqual({ low: 1, high: 5 })
  expect(inView(5, Infinity, 80, 32)).toEqual(inView(5, 80, 80, 32))
})
