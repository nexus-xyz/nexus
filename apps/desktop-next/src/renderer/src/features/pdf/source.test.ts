// @vitest-environment node
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { expect, it, vi } from 'vitest'
import { ranges } from './range'
import { PdfSource } from './source'

vi.mock('pdfjs-dist', () => import('pdfjs-dist/legacy/build/pdf.mjs'))

function make(bytes: Uint8Array, width = 4, wait = async () => {}, most?: number) {
  const block = vi.fn(async (at: number) => {
    await wait()
    return bytes.slice(at, at + width)
  })
  const source = new PdfSource({ bytes: bytes.slice(0, width), size: bytes.length, width, block, cut: false, sha256: 'test' }, most)
  return { source, block }
}

it('shares overlapping blocks and returns independent buffers', async () => {
  const bytes = Uint8Array.from({ length: 16 }, (_, i) => i)
  const { source, block } = make(bytes)
  const [a, b] = await Promise.all([source.read(2, 10), source.read(5, 12)])
  expect(a).toEqual(bytes.slice(2, 10))
  a.fill(0)
  expect(b).toEqual(bytes.slice(5, 12))
  expect(block.mock.calls).toEqual([[4], [8]])
  source.close()
})

it('limits outstanding reads to eight and moves a requested block ahead of the rest', async () => {
  const gate = Promise.withResolvers<void>()
  const { source, block } = make(new Uint8Array(48), 4, () => gate.promise)
  const all = source.whole()
  const last = source.read(47, 48)
  expect(block).toHaveBeenCalledTimes(8)
  gate.resolve()
  await Promise.all([all, last])
  expect(block.mock.calls[8]).toEqual([44])
  expect(block).toHaveBeenCalledTimes(11)
  source.close()
})

it('rejects invalid ranges before reading', async () => {
  const { source, block } = make(new Uint8Array(10))
  for (const [a, b] of [[-1, 3], [0, 11], [8, 7], [1.5, 7], [0, NaN], [Infinity, Infinity]] as const) {
    await expect(source.read(a, b)).rejects.toThrow(RangeError)
  }
  expect(await source.read(10, 10)).toHaveLength(0)
  expect(block).not.toHaveBeenCalled()
})

it('rejects active and queued reads on close', async () => {
  const { source } = make(new Uint8Array(100), 4, () => new Promise(() => {}))
  const all = source.whole()
  const last = source.read(99, 100)
  source.close()
  await expect(all).rejects.toThrow('closed')
  await expect(last).rejects.toThrow('closed')
})

it('keeps what it read, up to a limit, and lets the longest unused go', async () => {
  const { source, block } = make(new Uint8Array(20), 4, undefined, 8)
  await source.read(4, 8)
  await source.read(8, 12)
  await source.read(4, 8)
  await source.read(12, 16)
  expect(block).toHaveBeenCalledTimes(3)
  await source.read(4, 8)
  expect(block).toHaveBeenCalledTimes(3)
  await source.read(8, 12)
  expect(block).toHaveBeenCalledTimes(4)
  source.close()
})

it('reads the rest ahead once, and not of a file over the limit', async () => {
  const small = make(new Uint8Array(20))
  await small.source.read(8, 12)
  small.source.fill()
  await small.source.whole()
  expect(small.block).toHaveBeenCalledTimes(4)
  small.source.close()
  const large = make(new Uint8Array(20), 4, undefined, 8)
  large.source.fill()
  expect(large.block).not.toHaveBeenCalled()
})

const { pdfOf } = await vi.importActual<{ pdfOf(n: number): string }>('../../../../../dev/fake/pdf')
for (const broken of [false, true]) {
  it(broken ? 'opens a broken xref by reading the whole file' : 'reads page one and its text with only the head and tail blocks', async () => {
    const raw = atob(pdfOf(3))
    const at = raw.indexOf('xref')
    const padding = 4 * 1024 * 1024 - raw.length - (7 - String(at).length)
    const file = raw.slice(0, at) + ' '.repeat(padding) + raw.slice(at).replace(/startxref\n\d+/, 'startxref\n' + (broken ? 0 : at + padding))
    const bytes = new TextEncoder().encode(file)
    const width = 512 * 1024
    const { source, block } = make(bytes, width)
    const task = getDocument({ ...ranges(source, (error) => source.close(error)), verbosity: 0 })
    try {
      const pdf = await task.promise
      expect(pdf.numPages).toBe(3)
      const page = await pdf.getPage(1)
      expect((await page.getTextContent()).items).toContainEqual(expect.objectContaining({ str: 'Handbook, page 1.' }))
      expect(1 + block.mock.calls.length).toBe(broken ? Math.ceil(bytes.length / width) : 2)
    } finally {
      await task.destroy()
      source.close()
    }
  })
}

it('ends all reads when the file changes', async () => {
  const { source, block } = make(new Uint8Array(10))
  const changed = Object.assign(new Error('changed'), { kind: 'changed' })
  block.mockRejectedValueOnce(changed)
  await expect(source.read(4, 8)).rejects.toBe(changed)
  await expect(source.read(0, 1)).rejects.toBe(changed)
  expect(block).toHaveBeenCalledOnce()
})

it('opens an index worker document with no initial copy', async () => {
  const bytes = Uint8Array.from(atob(pdfOf(3)), (c) => c.charCodeAt(0))
  const read = vi.fn(async (begin: number, end: number) => bytes.slice(begin, end))
  const task = getDocument({ ...ranges({ head: new Uint8Array(), size: bytes.length, read }, (error) => { throw error }), verbosity: 0 })
  try {
    expect((await task.promise).numPages).toBe(3)
    expect(read).toHaveBeenCalledWith(0, bytes.length)
  } finally {
    await task.destroy()
  }
})
