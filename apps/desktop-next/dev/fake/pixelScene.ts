import { createHash } from 'node:crypto'
import { deflateSync } from 'node:zlib'

// A pixel scene made in code for the fake Gateway and its pictures: no art is kept in the repository. A small field at
// dusk, 128 by 72 art pixels, and its mask (R sky, G cloud, B 255 grass, 120 trees, 60 far hills).

const [W, H] = [128, 72]
const HORIZON = 0.5

const CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c >>> 0
})
const crc32 = (bytes: Buffer) => {
  let c = 0xffffffff
  for (const byte of bytes) c = CRC[(c ^ byte) & 0xff]! ^ (c >>> 8)
  return (c ^ 0xffffffff) >>> 0
}
function chunk(type: string, data: Buffer) {
  const head = Buffer.alloc(4)
  head.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const tail = Buffer.alloc(4)
  tail.writeUInt32BE(crc32(body))
  return Buffer.concat([head, body, tail])
}

/** An RGB PNG of `w` by `h` from `pixel(x, y)`. */
export function png(w: number, h: number, pixel: (x: number, y: number) => readonly [number, number, number]): Buffer {
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(w, 0)
  ihdr.writeUInt32BE(h, 4)
  ihdr.set([8, 2, 0, 0, 0], 8)
  const rows = Buffer.alloc((w * 3 + 1) * h)
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) rows.set(pixel(x, y), y * (w * 3 + 1) + 1 + x * 3)
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))])
}

type Part = 'sky' | 'cloud' | 'hill' | 'tree' | 'grass' | 'path'
function partAt(x: number, y: number): Part {
  const land = Math.round(H * HORIZON)
  if (y < land) {
    const hill = land - 6 + Math.round(3 * Math.sin(x / 9) + 2 * Math.sin(x / 4))
    if (y >= hill) return 'hill'
    const cloud = (y >= 8 && y < 11 && x % 48 >= 6 && x % 48 < 26) || (y >= 16 && y < 18 && x % 40 >= 20 && x % 40 < 32)
    return cloud ? 'cloud' : 'sky'
  }
  if (Math.abs(x - W / 2 - (y - land) * 0.8) < 2 + (y - land) / 6) return 'path'
  if (y < land + 6 && (x % 23 < 5 || x % 31 < 3)) return 'tree'
  return 'grass'
}

const COLOURS: Record<Part, readonly [number, number, number]> = { sky: [60, 40, 100], cloud: [236, 170, 180], hill: [90, 80, 120], tree: [40, 80, 60], grass: [70, 140, 70], path: [180, 150, 110] }
const MASK: Record<Part, readonly [number, number, number]> = { sky: [255, 0, 0], cloud: [255, 255, 0], hill: [0, 0, 60], tree: [0, 0, 120], grass: [0, 0, 255], path: [0, 0, 0] }

const shade = (x: number, y: number, [r, g, b]: readonly [number, number, number]) => {
  const k = (x * 7 + y * 13) % 5 === 0 ? 0.88 : 1
  return [Math.round(r * k), Math.round(g * k), Math.round(b * k)] as const
}

export const SCENE_PNG = png(W, H, (x, y) => shade(x, y, COLOURS[partAt(x, y)]))
export const MASK_PNG = png(W, H, (x, y) => MASK[partAt(x, y)])
const hash = (bytes: Buffer) => createHash('sha256').update(bytes).digest('hex')

/** The pictures by their hash, as Gateway's asset table keeps them. */
export const ASSETS: Record<string, Buffer> = { [hash(SCENE_PNG)]: SCENE_PNG, [hash(MASK_PNG)]: MASK_PNG }

/** A theme's `background` that draws them. */
export const BACKGROUND = { kind: 'pixel-scene', scene: `sha256:${hash(SCENE_PNG)}`, mask: `sha256:${hash(MASK_PNG)}`, size: [W, H], horizon: HORIZON, sky: ['#24193f', '#4e2a66', '#b9466a', '#f8bd92'], clouds: 1.1, wind: 1 }
