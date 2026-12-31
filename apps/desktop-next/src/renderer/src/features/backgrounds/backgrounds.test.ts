import { expect, test } from 'vitest'
import { ARTS, artOf, choiceOf } from './choice'
import { BAYER, drawer, gridOf, MEADOW_PARTS } from './fields'

test('None is the usual, and what cannot be read is the usual', () => {
  const usual = { pick: 'none', strength: 'normal', motion: true, coloured: false, themeScene: true }
  expect(choiceOf({})).toEqual(usual)
  expect(choiceOf({ pick: 'aurora', strength: 9, motion: 'yes', coloured: 'yes', themeScene: 'no' })).toEqual(usual)
  expect(choiceOf({ pick: 'daily', strength: 'bold', motion: false })).toEqual({ pick: 'daily', strength: 'bold', motion: false, coloured: false, themeScene: true })
  expect(choiceOf({ pick: 'meadow', coloured: true })).toMatchObject({ pick: 'meadow', coloured: true })
})

test('Daily picks the same art on each day as before Meadow had colours', () => {
  // Days 20 000 to 20 013 since 1970: two turns of the seven.
  const days = Array.from({ length: 14 }, (_, day) => artOf('daily', (20_000 + day) * 86_400_000 + 3_600_000))
  expect(days).toEqual(['lattice', 'orbits', 'convergence', 'moire', 'horizon', 'meadow', 'eclipse', 'lattice', 'orbits', 'convergence', 'moire', 'horizon', 'meadow', 'eclipse'])
})

test('coloured Meadow tells each dot its part: sky and clouds above, grass below', () => {
  const grid = gridOf(640, 400)
  const levels = drawer('meadow', grid)
  levels(0)
  const parts = levels.parts!
  expect(parts).toHaveLength(grid.cols * grid.rows)
  const at = (part: (typeof MEADOW_PARTS)[number]) => MEADOW_PARTS.indexOf(part)
  const row = (r: number) => [...parts.slice(r * grid.cols, (r + 1) * grid.cols)]
  expect(row(0).every((p) => p === at('sky') || p === at('cloud'))).toBe(true)
  expect(row(grid.rows - 1).every((p) => p === at('grass'))).toBe(true)
  for (const part of MEADOW_PARTS) expect(parts.includes(at(part))).toBe(true)
  // The other arts have one ink.
  for (const art of ARTS) if (art !== 'meadow') expect(drawer(art, grid).parts).toBeUndefined()
})

test('Daily shows each art once in seven days', () => {
  expect(ARTS).toHaveLength(7)
  const days = ARTS.map((_, day) => artOf('daily', (20_000 + day) * 86_400_000))
  expect(new Set(days)).toEqual(new Set(ARTS))
  expect(artOf('daily', 0)).toBe('eclipse')
  expect(artOf('daily', 6 * 86_400_000)).toBe('meadow')
  expect(artOf('none')).toBeUndefined()
})

test('a dot has a gap beside it, and the grid covers the room', () => {
  for (const [width, height] of [[1280, 800], [2560, 1600], [760, 1400], [3840, 1080]] as const) {
    const grid = gridOf(width, height)
    expect(grid.dot).toBeLessThan(grid.cell)
    expect(grid.cols * grid.cell).toBeGreaterThanOrEqual(width)
    expect(grid.rows * grid.cell).toBeGreaterThanOrEqual(height)
  }
})

test('the thresholds are each of 64 steps once', () => {
  expect([...BAYER].map((t) => Math.round(t * 64 - 0.5)).sort((a, b) => a - b)).toEqual(Array.from({ length: 64 }, (_, i) => i))
  expect([BAYER[0], BAYER[1]]).toEqual([0.5 / 64, 32.5 / 64])
})

test('in Meadow the clouds drift and the grass sways', () => {
  const grid = gridOf(640, 400)
  const levels = drawer('meadow', grid)
  const first = levels(0).slice()
  const later = levels(30)
  const changed = (from: number, to: number) => first.slice(from * grid.cols, to * grid.cols).some((v, i) => v !== later[from * grid.cols + i])
  expect(changed(0, Math.floor(grid.rows * 0.35))).toBe(true)
  expect(changed(Math.floor(grid.rows * 0.75), grid.rows)).toBe(true)
})

test('coloured Meadow has more dots in its sky and hills, and stays quiet', () => {
  const grid = gridOf(640, 400)
  const lit = (levels: Uint8Array, from: number, to: number) => levels.slice(from * grid.cols, to * grid.cols).reduce((sum, v) => sum + (v > 5 ? 1 : 0), 0)
  const sky = Math.floor(grid.rows * 0.4)
  const plain = drawer('meadow', grid)(0).slice()
  const coloured = drawer('meadow', grid, true)(0)
  expect(lit(coloured, 0, sky)).toBeGreaterThan(1.5 * lit(plain, 0, sky))
  expect(lit(coloured, 0, grid.rows) / coloured.length).toBeLessThan(0.35)
})

test.each(ARTS)('%s lights some dots, moves, and draws the same time the same way', (art) => {
  const levels = drawer(art, gridOf(640, 400))
  const first = levels(0).slice()
  const lit = first.reduce((sum, v) => sum + (v > 5 ? 1 : 0), 0)
  expect(lit / first.length).toBeGreaterThan(0.02)
  expect(lit / first.length).toBeLessThan(0.35)
  const later = levels(4)
  expect(first.reduce((sum, v, i) => sum + (v > 5 && v !== later[i] ? 1 : 0), 0) / lit).toBeGreaterThan(0.01)
  expect(levels(0)).toEqual(first)
})
