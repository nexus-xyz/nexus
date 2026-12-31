import type { Picture } from './grid'

// A pixel scene's mask, made from its art (backgrounds/pixel/scene.ts says what it means): R 255 sky, G 255 cloud,
// B 255 grass, 120 bushes and trees, 60 mountains and far hills, 0 anything else. The sky is, in each column, what lies
// above the land: from the top down while the colour goes on smoothly (a gradient) or is cloud. A cloud is near-white
// in the sky. The land is told by its colour.

export interface Made {
  mask: Picture
  /** Where the sky meets the land, as a share of the height: the middle column's horizon, within 0.2 to 0.8. */
  horizon: number
  /** The sky's colours from the top down to the horizon, `#rrggbb`: 2 to 4 of them. */
  sky: string[]
}

/** How far one sky pixel's colour may be from the one above it (sum of the channels' differences) for a gradient. */
const SMOOTH = 48
/** How far the top of a column may be from the sky's own colour, for that column to start with sky. */
const START = 72
/** How far one pixel of a cloud may be from the one above it. */
const SHADE = 80

type Colour = readonly number[]
const lum = ([r, g, b]: Colour) => 0.299 * r! + 0.587 * g! + 0.114 * b!
const cloudish = (rgb: Colour) => lum(rgb) >= 205 && rgb[2]! - rgb[0]! < 45
const distance = (a: readonly number[], b: readonly number[]) => Math.abs(a[0]! - b[0]!) + Math.abs(a[1]! - b[1]!) + Math.abs(a[2]! - b[2]!)
const hex = (rgb: readonly number[]) => '#' + rgb.map((value) => Math.round(value).toString(16).padStart(2, '0')).join('')

/** The kind of a land pixel: B of the mask. */
function land(rgb: Colour): number {
  const [r, g, b] = rgb as [number, number, number]
  const l = lum(rgb)
  if (g > r + 10 && g > b + 20 && l >= 110) return 255
  if (g > r && l < 110) return 120
  if (b > r + 40 && l >= 120) return 60
  return 0
}

export function makeMask(art: Picture): Made {
  const { width, height, data } = art
  const at = (x: number, y: number) => [data[(y * width + x) * 4]!, data[(y * width + x) * 4 + 1]!, data[(y * width + x) * 4 + 2]!] as const
  // The sky's own colour: the most common colour of the top row that is no cloud.
  const top = new Map<string, { n: number; rgb: readonly number[] }>()
  for (let x = 0; x < width; x++) {
    const rgb = at(x, 0)
    if (cloudish(rgb)) continue
    const key = rgb.map((value) => value >> 3).join()
    top.set(key, { n: (top.get(key)?.n ?? 0) + 1, rgb })
  }
  const own = [...top.values()].reduce<{ n: number; rgb: readonly number[] } | null>((a, b) => (!a || b.n > a.n ? b : a), null)?.rgb

  /**
   * Walks down column `x`: 0 for land, 1 plain sky, 2 cloud, for each row. `row(y)`: the plain sky's colour in that row,
   * once a first walk has found it; the sky under a cloud is lighter than above it when the sky grows lighter downward.
   */
  const walk = (x: number, row: (y: number) => readonly number[] | undefined) => {
    const kinds = new Uint8Array(height)
    // `plain` is the plain sky here, `inCloud` whether the last pixel was cloud.
    let plain: readonly number[] | undefined
    let inCloud = false
    let last: readonly number[] | null = null
    /** What `rgb` is from here: plain sky, cloud, or neither (the land). */
    const kind = (rgb: readonly number[]): 'sky' | 'cloud' | null => {
      if (!plain) return own && distance(rgb, own) <= START ? 'sky' : cloudish(rgb) ? 'cloud' : null
      if (distance(rgb, plain) <= SMOOTH) return 'sky'
      // A cloud is lighter than the sky around it, in every colour; its shaded side goes on smoothly from its light side.
      if (cloudish(rgb) || (lum(rgb) >= lum(plain) + 8 && rgb.every((value, c) => value >= plain![c]! - 10))) return 'cloud'
      if (inCloud && last && distance(rgb, last) <= SHADE && lum(rgb) >= lum(plain) - 12) return 'cloud'
      return null
    }
    for (let y = 0; y < height; y++) {
      plain = row(y) ?? plain
      let what = kind(at(x, y))
      // One odd pixel is no horizon: the land goes on below it.
      if (!what && y + 1 < height && kind(at(x, y + 1))) what = inCloud ? 'cloud' : 'sky'
      if (!what) break
      kinds[y] = what === 'cloud' ? 2 : 1
      inCloud = what === 'cloud'
      last = at(x, y)
      if (what === 'sky' && distance(last, plain ?? last) <= SMOOTH) plain = last
    }
    return kinds
  }

  // A first walk finds the plain sky of each row; the second walks with it.
  const first = Array.from({ length: width }, (_, x) => walk(x, () => undefined))
  const rows = Array.from({ length: height }, (_, y) => {
    const plain = first.flatMap((kinds, x) => (kinds[y] === 1 ? [at(x, y)] : []))
    if (plain.length < Math.max(3, width / 20)) return undefined
    return [0, 1, 2].map((c) => plain.map((rgb) => rgb[c]!).sort((a, b) => a - b)[plain.length >> 1]!)
  })
  const mask: Picture = { width, height, data: new Uint8ClampedArray(width * height * 4) }
  const horizons: number[] = []
  for (let x = 0; x < width; x++) {
    const kinds = walk(x, (y) => rows[y])
    const y = kinds.indexOf(0)
    horizons.push(y < 0 ? height : y)
    for (let row = 0; row < height; row++) {
      const i = (row * width + x) * 4
      if (row < (y < 0 ? height : y)) mask.data.set([255, kinds[row] === 2 ? 255 : 0, 0, 255], i)
      else mask.data.set([0, 0, land(at(x, row)), 255], i)
    }
  }
  const middle = [...horizons].sort((a, b) => a - b)[Math.floor(width / 2)]!
  const horizon = Math.round(Math.min(0.8, Math.max(0.2, middle / height)) * 1000) / 1000

  // The sky's colours: the mean of its plain pixels in four bands from the top to the horizon.
  const bands = Array.from({ length: 4 }, () => ({ n: 0, sum: [0, 0, 0] }))
  for (let y = 0; y < Math.max(1, middle); y++)
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4
      if (mask.data[i] !== 255 || mask.data[i + 1] === 255) continue
      const band = bands[Math.min(3, Math.floor((y / Math.max(1, middle)) * 4))]!
      band.n++
      at(x, y).forEach((value, c) => (band.sum[c]! += value))
    }
  const sky = bands.filter(({ n }) => n).map(({ n, sum }) => hex(sum.map((value) => value / n)))
  // Too little sky to tell: the top and the foot of the art.
  if (sky.length < 2) return { mask, horizon, sky: sky.length ? [sky[0]!, sky[0]!] : [hex(at(0, 0)), hex(at(0, height - 1))] }
  return { mask, horizon, sky }
}
