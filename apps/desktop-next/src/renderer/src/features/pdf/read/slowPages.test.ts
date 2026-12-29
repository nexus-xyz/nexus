import { createCanvas, loadImage } from '@napi-rs/canvas'
import { afterEach, expect, it, vi } from 'vitest'
import { decode, encode, partOf } from './slowPages'

afterEach(() => vi.unstubAllGlobals())

it('groups nearby scales and separates larger zoom changes', () => {
  expect(partOf(2, 1.01, 'dark')).toBe(partOf(2, 1, 'dark'))
  expect(partOf(2, 1.25, 'dark')).toBe('page-2-1.25-dark')
  expect(partOf(2, 1.25, 'dark')).not.toBe(partOf(2, 1, 'dark'))
})

it('keeps small PNGs and switches large PNGs to JPEG', async () => {
  const small = new Blob([Uint8Array.of(1)])
  const large = new Blob([new Uint8Array(1_500_001)])
  const jpeg = new Blob([Uint8Array.of(2)])
  const convertToBlob = vi.fn().mockResolvedValueOnce(small).mockResolvedValueOnce(large).mockResolvedValueOnce(jpeg)
  const canvas = { convertToBlob } as unknown as OffscreenCanvas
  expect(await encode(canvas)).toEqual(Uint8Array.of(1))
  expect(await encode(canvas)).toEqual(Uint8Array.of(2))
  expect(convertToBlob.mock.calls).toEqual([[{ type: 'image/png' }], [{ type: 'image/png' }], [{ type: 'image/jpeg', quality: 0.92 }]])
})

it('round trips the pixels of a 2 by 2 page', async () => {
  const canvas = createCanvas(2, 2)
  const context = canvas.getContext('2d')
  context.fillStyle = 'red'
  context.fillRect(0, 1, 1, 1)
  vi.stubGlobal('createImageBitmap', async (blob: Blob) => {
    const image = await loadImage(new Uint8Array(await blob.arrayBuffer()))
    const copy = createCanvas(image.width, image.height)
    copy.getContext('2d').drawImage(image, 0, 0)
    return copy
  })
  const result = await decode(await encode(canvas as unknown as OffscreenCanvas)) as unknown as typeof canvas
  expect([result.width, result.height]).toEqual([2, 2])
  expect(result.getContext('2d').getImageData(0, 0, 2, 2).data).toEqual(context.getImageData(0, 0, 2, 2).data)
})
