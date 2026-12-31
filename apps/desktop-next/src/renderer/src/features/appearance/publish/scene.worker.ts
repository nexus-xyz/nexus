import { artOf, fits, type Picture } from './grid'
import { makeMask } from './mask'

// The heavy part of a theme's background, away from the page: the chosen PNG decoded, rebuilt on its pixel grid and
// its mask made, both written as PNG again. Pictures go back as base64, which is how they are kept, shown and uploaded,
// each with the SHA-256 of its bytes.

/** A picture, made into a scene and its mask; or a scene with the `mask` that comes with it. */
export type Ask = { bytes: ArrayBuffer; mask?: ArrayBuffer }
export interface Png {
  png: string
  hash: string
}
export type Said = { ok: false; problem: string } | { ok: true; scene: Png; mask: Png; size: [number, number]; horizon: number; sky: string[] }

/** The most a background's PNG may be: Gateway keeps about 1 MB. */
const MAX_PNG = 1_000_000
/** The largest picture this decodes: pixel art drawn bigger, not a poster. */
const MAX_SIDE = 8192
const SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]

async function decode(bytes: ArrayBuffer): Promise<Picture> {
  const head = new Uint8Array(bytes, 0, Math.min(8, bytes.byteLength))
  if (!SIGNATURE.every((byte, at) => head[at] === byte)) throw new Error('Choose a PNG picture.')
  let image: ImageBitmap
  try {
    image = await createImageBitmap(new Blob([bytes], { type: 'image/png' }), { premultiplyAlpha: 'none', colorSpaceConversion: 'none' })
  } catch {
    throw new Error("This file isn't a whole PNG picture. Choose another one.")
  }
  if (image.width > MAX_SIDE || image.height > MAX_SIDE) throw new Error('This picture is too big. Choose a smaller one.')
  const canvas = new OffscreenCanvas(image.width, image.height)
  const context = canvas.getContext('2d', { willReadFrequently: true })!
  context.drawImage(image, 0, 0)
  const { data } = context.getImageData(0, 0, image.width, image.height)
  image.close()
  return { width: canvas.width, height: canvas.height, data }
}

/** `picture` as an opaque PNG, in base64, and its hash. */
async function encode({ width, height, data }: Picture): Promise<Png> {
  const solid = new Uint8ClampedArray(data)
  for (let at = 3; at < solid.length; at += 4) solid[at] = 255
  const canvas = new OffscreenCanvas(width, height)
  canvas.getContext('2d')!.putImageData(new ImageData(solid, width, height), 0, 0)
  const bytes = new Uint8Array(await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer())
  if (bytes.length > MAX_PNG) throw new Error('This picture is over 1 MB as a PNG. Choose a simpler one.')
  let text = ''
  for (let at = 0; at < bytes.length; at += 32_768) text += String.fromCharCode(...bytes.subarray(at, at + 32_768))
  const hash = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)), (byte) => byte.toString(16).padStart(2, '0')).join('')
  return { png: btoa(text), hash }
}

async function answer({ bytes, mask: given }: Ask): Promise<Said> {
  // A scene that comes with its own mask is art already: both the same size, within a background's bounds.
  const art = given ? await decode(bytes) : artOf(await decode(bytes)).art
  const made = makeMask(art)
  let mask = made.mask
  if (given) {
    mask = await decode(given)
    if (mask.width !== art.width || mask.height !== art.height) throw new Error(`A mask is the size of its scene: ${art.width}×${art.height} pixels. This one is ${mask.width}×${mask.height}.`)
    if (!fits(art.width, art.height)) throw new Error(`A scene is 64×64 to 512×288 pixels. This one is ${art.width}×${art.height}.`)
  }
  return { ok: true, scene: await encode(art), mask: await encode(mask), size: [art.width, art.height], horizon: made.horizon, sky: made.sky }
}

self.onmessage = ({ data }: MessageEvent<Ask>) => {
  answer(data).then(
    (said) => postMessage(said),
    (error: unknown) => postMessage({ ok: false, problem: error instanceof Error ? error.message : "Couldn't read this picture." } satisfies Said),
  )
}
