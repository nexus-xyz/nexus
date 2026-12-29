import { expect, test } from 'vitest'
import { ARTS, artOf, choiceOf } from './choice'
import { BAYER, drawer, gridOf } from './fields'

test('None is the usual, and what cannot be read is the usual', () => {
  const usual = { pick: 'none', strength: 'normal', motion: true }
  expect(choiceOf({})).toEqual(usual)
  expect(choiceOf({ pick: 'aurora', strength: 9, motion: 'yes' })).toEqual(usual)
  expect(choiceOf({ pick: 'daily', strength: 'bold', motion: false })).toEqual({ pick: 'daily', strength: 'bold', motion: false })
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
