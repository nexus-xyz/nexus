import type { NativeImage } from 'electron'
import { expect, it } from 'vitest'
import { jpegOf } from './picture'

/** A stand-in whose JPEG has as many bytes as `bytes` says for its size. */
function pictureOf(width: number, height: number, bytes: (width: number) => number, made: string[]): NativeImage {
  return {
    getSize: () => ({ width, height }),
    resize: (to: { width: number }) => pictureOf(to.width, Math.round((height * to.width) / width), bytes, made),
    toJPEG(quality: number) {
      made.push(`${width}x${height} at ${quality}`)
      return Buffer.alloc(bytes(width))
    },
    toPNG() {
      throw new Error('A PNG holds the main process for a second')
    },
  } as unknown as NativeImage
}

it('encodes once, no larger than a model looks at', async () => {
  const made: string[] = []
  await jpegOf(pictureOf(3024, 1800, () => 300, made), 1_000)
  await jpegOf(pictureOf(900, 850, () => 300, made), 1_000)
  await jpegOf(pictureOf(800, 4000, () => 300, made), 1_000)
  expect(made).toEqual(['1600x952 at 85', '900x850 at 85', '400x2000 at 85'])
})

it('goes smaller while it is too long', async () => {
  const made: string[] = []
  expect((await jpegOf(pictureOf(1600, 1000, (width) => width, made), 1_700)).length).toBeLessThanOrEqual(1_700)
  expect(made).toEqual(['1600x1000 at 85', '1200x750 at 75'])
})

it('lets other work of the main process in before each step', async () => {
  let others = 0
  const made: string[] = []
  const tick = () => setImmediate(() => made.length === 0 && (others++, tick()))
  tick()
  await jpegOf(pictureOf(3024, 1800, () => 300, made), 1_000)
  expect(others).toBeGreaterThan(0)
})
