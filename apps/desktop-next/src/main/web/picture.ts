import type { NativeImage } from 'electron'

// A picture of a page, for a model. Making it holds the main process, and with it every window: a PNG of a photo on a
// sharp screen takes over a second, and a JPEG of 1,600 points about 30 ms.

/** Wider or higher than this, a model makes it smaller itself. */
const WIDE = 1_600
const HIGH = 2_000
/** The best first. Almost every page fits with that one. */
const TRIES = [
  { part: 1, quality: 85 },
  { part: 0.75, quality: 75 },
  { part: 0.5, quality: 70 },
]

/** Whatever waits in the main process goes first. */
const letGo = () => new Promise<void>((resolve) => setImmediate(resolve))

/** The picture as a JPEG in base64, no longer than `most`. */
export async function jpegOf(picture: NativeImage, most: number): Promise<string> {
  const { width, height } = picture.getSize()
  const fits = Math.min(1, WIDE / width, HIGH / height)
  let data = ''
  for (const { part, quality } of TRIES) {
    await letGo()
    const small = fits * part < 1 ? picture.resize({ width: Math.max(1, Math.round(width * fits * part)), quality: 'good' }) : picture
    await letGo()
    data = small.toJPEG(quality).toString('base64')
    if (data.length <= most) break
  }
  return data
}
