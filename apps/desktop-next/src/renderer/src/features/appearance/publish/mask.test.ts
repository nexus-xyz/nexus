import { describe, expect, it } from 'vitest'
import type { Picture } from './grid'
import { makeMask } from './mask'

// A small scene made here: a sky from violet down to rose, a white cloud, far hills on the horizon in a few columns,
// then grass with a bush and a path.
const [W, H, LAND] = [96, 64, 30]
const GRASS = [70, 160, 60]
const BUSH = [30, 70, 40]
const HILL = [110, 120, 200]
const PATH = [180, 150, 110]
const CLOUD = [250, 250, 250]
const skyAt = (y: number) => [40 + (160 * y) / LAND, 30 + (90 * y) / LAND, 90 + (30 * y) / LAND].map(Math.round)

function partAt(x: number, y: number): number[] {
  if (y < LAND) {
    if (x >= 40 && x < 52 && y >= LAND - 4) return HILL
    if (y >= 5 && y < 8 && x >= 10 && x < 30) return CLOUD
    return skyAt(y)
  }
  if (x >= 60 && x < 66) return PATH
  if (x >= 20 && x < 28 && y < LAND + 5) return BUSH
  return GRASS
}

const scene = (): Picture => {
  const data = new Uint8ClampedArray(W * H * 4)
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) data.set([...partAt(x, y), 255], (y * W + x) * 4)
  return { width: W, height: H, data }
}
const at = (picture: Picture, x: number, y: number) => [...picture.data.subarray((y * picture.width + x) * 4, (y * picture.width + x) * 4 + 3)]

describe('the mask made from a scene', () => {
  const made = makeMask(scene())
  it('is the sky above the land in each column, clouds in it', () => {
    expect(at(made.mask, 0, 0)).toEqual([255, 0, 0])
    expect(at(made.mask, 70, LAND - 1)).toEqual([255, 0, 0])
    expect(at(made.mask, 15, 6)).toEqual([255, 255, 0])
    expect(at(made.mask, 70, LAND)).toEqual([0, 0, 255])
    // The hills stand on the horizon: below the sky in their columns.
    expect(at(made.mask, 45, LAND - 5)).toEqual([255, 0, 0])
    expect(at(made.mask, 45, LAND - 4)).toEqual([0, 0, 60])
  })
  it('tells grass, bushes and what is neither by their colour', () => {
    expect(at(made.mask, 5, 50)).toEqual([0, 0, 255])
    expect(at(made.mask, 22, LAND + 2)).toEqual([0, 0, 120])
    expect(at(made.mask, 62, 50)).toEqual([0, 0, 0])
  })
  it('finds the horizon and the sky’s colours from the top down', () => {
    expect(made.horizon).toBeCloseTo(LAND / H, 3)
    expect(made.sky).toHaveLength(4)
    expect(made.sky.every((colour) => /^#[0-9a-f]{6}$/.test(colour))).toBe(true)
    const red = made.sky.map((colour) => parseInt(colour.slice(1, 3), 16))
    expect(red).toEqual([...red].sort((a, b) => a - b))
  })
  it('keeps the horizon within what a background allows', () => {
    const allSky: Picture = { width: 64, height: 64, data: new Uint8ClampedArray(64 * 64 * 4).map((_, i) => (i % 4 === 3 ? 255 : 120)) }
    const made = makeMask(allSky)
    expect(made.horizon).toBe(0.8)
    expect(made.sky).toHaveLength(4)
  })
})
