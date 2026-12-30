import { artOf, NoGrid, type Picture } from './grid'
import { makeMask } from './mask'

// The heavy part of a theme's background, away from the page: the chosen PNG decoded, rebuilt on its pixel grid and
// its mask made, both written as PNG again. Pictures go back as base64, which is how they are shown and uploaded.

/** `period`: how many picture pixels one art pixel is, when the person says so (1: as it is). */
export type Ask = { kind: 'scene'; bytes: ArrayBuffer; period?: number } | { kind: 'mask'; bytes: ArrayBuffer; size: [number, number] }
/** `noGrid`: no pixel grid was found in a picture too big as it is; the person may say how big an art pixel is. */
export type Said = { ok: false; problem: string; noGrid?: boolean } | { ok: true; kind: 'scene'; scene: string; mask: string; size: [number, number]; horizon: number; sky: string[]; period: number | null } | { ok: true; kind: 'mask'; mask: string }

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

/** `picture` as an opaque PNG, in base64. */
async function encode({ width, height, data }: Picture): Promise<string> {
  const solid = new Uint8ClampedArray(data)
  for (let at = 3; at < solid.length; at += 4) solid[at] = 255
  const canvas = new OffscreenCanvas(width, height)
  canvas.getContext('2d')!.putImageData(new ImageData(solid, width, height), 0, 0)
  const bytes = new Uint8Array(await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer())
  if (bytes.length > MAX_PNG) throw new Error('This picture is over 1 MB as a PNG. Choose a simpler one.')
  let text = ''
  for (let at = 0; at < bytes.length; at += 32_768) text += String.fromCharCode(...bytes.subarray(at, at + 32_768))
  return btoa(text)
}

async function answer(ask: Ask): Promise<Said> {
  const picture = await decode(ask.bytes)
  if (ask.kind === 'mask') {
    const [w, h] = ask.size
    if (picture.width !== w || picture.height !== h) throw new Error(`A mask is the size of its scene: ${w}×${h} pixels. This one is ${picture.width}×${picture.height}.`)
    return { ok: true, kind: 'mask', mask: await encode(picture) }
  }
  const { art, period } = artOf(picture, ask.period)
  const { mask, horizon, sky } = makeMask(art)
  return { ok: true, kind: 'scene', scene: await encode(art), mask: await encode(mask), size: [art.width, art.height], horizon, sky, period }
}

self.onmessage = ({ data }: MessageEvent<Ask>) => {
  answer(data).then(
    (said) => postMessage(said),
    (error: unknown) => postMessage({ ok: false, problem: error instanceof Error ? error.message : "Couldn't read this picture.", noGrid: error instanceof NoGrid } satisfies Said),
  )
}
