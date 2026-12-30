import { describe, expect, it } from 'vitest'
import { artOf, findGrid, NoGrid, type Picture, rebuild } from './grid'

/** A small random generator, the same each run. */
function random(seed: number) {
  let s = seed >>> 0
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 2 ** 32)
}

const PALETTE = [[36, 25, 63], [78, 42, 102], [185, 70, 106], [248, 189, 146], [70, 140, 70], [40, 80, 60], [180, 150, 110]]

/** Pixel art of `w` by `h`: blocks of the palette, two to five pixels long, so that it has flat runs as art does. */
function art(w: number, h: number, seed = 1): Picture {
  const next = random(seed)
  const data = new Uint8ClampedArray(w * h * 4)
  for (let y = 0; y < h; y++) {
    let colour = PALETTE[0]!
    for (let x = 0; x < w; x++) {
      if (x === 0 || next() < 0.35) colour = PALETTE[Math.floor(next() * PALETTE.length)]!
      // Every other row takes the row above in places, as shapes do.
      const above = y > 0 && next() < 0.3 ? [...data.subarray(((y - 1) * w + x) * 4, ((y - 1) * w + x) * 4 + 3)] : colour
      data.set([...above, 255], (y * w + x) * 4)
    }
  }
  return { width: w, height: h, data }
}

/**
 * `small` drawn bigger by `period` (not a whole number: blocks 5 and 6 pixels wide), from `phase`, with a little noise
 * and a soft edge between blocks, as a model's picture has.
 */
function upscale(small: Picture, period: number, phase = 2.3, noise = 6, seed = 7): Picture {
  const next = random(seed)
  const [w, h] = [Math.floor(small.width * period + phase), Math.floor(small.height * period + phase)]
  const data = new Uint8ClampedArray(w * h * 4)
  const cell = (v: number, n: number) => Math.min(n - 1, Math.max(0, Math.floor((v - phase) / period)))
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const at = (cell(y, small.height) * small.width + cell(x, small.width)) * 4
      const soft = (x - phase) % period < 0.6 ? 0.8 : 1
      for (let c = 0; c < 3; c++) data[(y * w + x) * 4 + c] = small.data[at + c]! * soft + (next() - 0.5) * noise
      data[(y * w + x) * 4 + 3] = 255
    }
  return { width: w, height: h, data }
}

const same = (a: Picture, b: Picture) => {
  let close = 0
  for (let at = 0; at < a.data.length; at += 4) if ([0, 1, 2].every((c) => Math.abs(a.data[at + c]! - b.data[at + c]!) <= 8)) close++
  return close / (a.width * a.height)
}

describe('the pixel grid of a picture drawn bigger', () => {
  it('is found at its own period, also an uneven one', () => {
    for (const period of [4, 5.5, 7.25]) {
      const grid = findGrid(upscale(art(40, 30), period))
      expect(grid?.period).toBeCloseTo(period, 1)
    }
  })
  it('is not taken for twice its period when most shapes are two art pixels wide', () => {
    const next = random(11)
    const pairs = Array.from({ length: 40 * 30 }, () => PALETTE[Math.floor(next() * PALETTE.length)]!)
    const small: Picture = { width: 80, height: 60, data: new Uint8ClampedArray(80 * 60 * 4) }
    for (let y = 0; y < 60; y++)
      for (let x = 0; x < 80; x++) small.data.set([...((x * 7 + y * 3) % 11 === 0 ? [250, 250, 250] : pairs[(y >> 1) * 40 + (x >> 1)]!), 255], (y * 80 + x) * 4)
    expect(findGrid(upscale(small, 4, 0, 0))?.period).toBeCloseTo(4, 1)
  })
  it('rebuilds the art at its own resolution, pixel for pixel', () => {
    const small = art(70, 66, 3)
    const big = upscale(small, 5.5)
    const grid = findGrid(big)!
    const rebuilt = rebuild(big, grid)
    expect([rebuilt.width, rebuilt.height]).toEqual([70, 66])
    expect(same(rebuilt, small)).toBeGreaterThan(0.99)
  })
  it('is not there in a picture that was never drawn bigger', () => {
    const next = random(9)
    const noise = { width: 160, height: 100, data: new Uint8ClampedArray(160 * 100 * 4).map(() => Math.floor(next() * 256)) }
    expect(findGrid(noise)).toBeNull()
    expect(findGrid(art(120, 80))).toBeNull()
    expect(findGrid({ width: 80, height: 80, data: new Uint8ClampedArray(80 * 80 * 4).fill(200) })).toBeNull()
  })
})

describe('the art of a chosen picture', () => {
  it('is rebuilt when it was drawn bigger, and kept as it is when it is already art', () => {
    const small = art(70, 66, 4)
    expect(artOf(upscale(small, 5.5))).toMatchObject({ art: { width: 70, height: 66 } })
    expect(artOf(upscale(small, 5.5)).period).toBeCloseTo(5.5, 1)
    expect(artOf(small)).toEqual({ art: small, period: null })
  })
  it('must end within a background’s size, else the person picks another', () => {
    expect(() => artOf(upscale(art(40, 30), 5.5))).toThrow(/40×30 art pixels once rebuilt on a 5\.\d+-pixel grid\. A background is at least 64×64/)
    expect(() => artOf(art(600, 120), 1)).toThrow('A background is at most 512×288')
    expect(() => artOf(art(40, 30))).toThrow('A background is at least 64×64')
  })
  it('asks how big an art pixel is when no grid can be found in a picture too big as it is, and rebuilds on that', () => {
    // Blocks 3 to 8 pixels wide at random, 5.5 on average: no grid to find, as in a picture a model drew.
    const next = random(5)
    const small = art(100, 70, 6)
    const cuts = (n: number) => Array.from({ length: n }, () => 3 + Math.floor(next() * 6)).reduce<number[]>((all, w) => [...all, (all.at(-1) ?? 0) + w], [])
    const [xs, ys] = [cuts(100), cuts(70)]
    const [w, h] = [xs.at(-1)!, ys.at(-1)!]
    const uneven: Picture = { width: w, height: h, data: new Uint8ClampedArray(w * h * 4) }
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const at = (ys.findIndex((end) => y < end) * 100 + xs.findIndex((end) => x < end)) * 4
        uneven.data.set([...small.data.subarray(at, at + 3), 255], (y * w + x) * 4)
      }
    expect(findGrid(uneven)).toBeNull()
    expect(() => artOf(uneven)).toThrow(NoGrid)
    const { art: rebuilt, period } = artOf(uneven, 5.5)
    expect(period).toBe(5.5)
    expect(Math.abs(rebuilt.width - w / 5.5)).toBeLessThanOrEqual(1)
    expect(Math.abs(rebuilt.height - h / 5.5)).toBeLessThanOrEqual(1)
  })
})
