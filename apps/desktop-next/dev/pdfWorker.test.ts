import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { pdfWorkerCode, plainStreams } from '../vite.pdfWorker'

it.each(['pdf.worker.mjs', 'pdf.worker.min.mjs'])('finds the one place in %s where a part of the file gets its stream', (name) => {
  const code = readFileSync(`node_modules/pdfjs-dist/build/${name}`, 'utf8')
  const made = plainStreams(code)
  const at = made.indexOf('if(this.isDataLoaded||')
  expect(at).toBeGreaterThan(made.indexOf('class ChunkedStream extends Stream'))
  expect(at).toBeLessThan(made.indexOf('ChunkedStreamSubstream'))
  expect(made.indexOf('if(this.isDataLoaded||', at + 1)).toBe(-1)
})

it('has the pictures of the worker made without the graphics card', () => {
  const asked: unknown[] = []
  class OffscreenCanvas {
    getContext(...all: unknown[]) {
      asked.push(all)
    }
  }
  const code = pdfWorkerCode(readFileSync('node_modules/pdfjs-dist/build/pdf.worker.min.mjs', 'utf8'))
  new Function('OffscreenCanvas', code.slice(0, code.indexOf('\n')))(OffscreenCanvas)
  const canvas = new OffscreenCanvas()
  canvas.getContext('2d')
  canvas.getContext('2d', { alpha: false })
  canvas.getContext('webgl2')
  expect(asked).toEqual([['2d', { willReadFrequently: true }], ['2d', { willReadFrequently: true, alpha: false }], ['webgl2', undefined]])
})

it('has the browser read the photos, and gives them to pdf.js as plain pictures', async () => {
  const made: unknown[][] = []
  const scope = {} as { ImageDecoder: new (photo: object) => { decode(): Promise<{ image: unknown }>; close(): void } }
  const own = { isTypeSupported: async (type: string) => type === 'image/jpeg' }
  const picture = async (...all: unknown[]) => {
    made.push(all)
    return 'picture'
  }
  const code = pdfWorkerCode(readFileSync('node_modules/pdfjs-dist/build/pdf.worker.min.mjs', 'utf8'))
  new Function('ImageDecoder', 'globalThis', 'createImageBitmap', code.split('\n')[1]!)(own, scope, picture)
  const type = 'image/jpeg'
  // A part of the file: only its own bytes.
  const data = new Uint8Array([1, 2, 3, 4]).subarray(1, 3)
  expect(await new scope.ImageDecoder({ data, type }).decode()).toEqual({ image: 'picture' })
  await new scope.ImageDecoder({ data, type, desiredWidth: 5, desiredHeight: 4 }).decode()
  expect(made.map(([, size]) => size)).toEqual([{}, { resizeWidth: 5, resizeHeight: 4 }])
  const blob = made[0]![0] as Blob
  expect([blob.type, blob.size]).toEqual([type, 2])
  await expect((scope.ImageDecoder as unknown as typeof own).isTypeSupported('image/png')).resolves.toBe(false)
})

it('stops the build when pdf.js reads its ranges in another way', () => {
  expect(() => plainStreams('class ChunkedStream extends Stream{}')).toThrow('vite.pdfWorker.ts')
})
