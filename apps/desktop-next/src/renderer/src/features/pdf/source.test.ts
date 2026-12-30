// @vitest-environment node
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { expect, it, vi } from 'vitest'
import { ranges } from './range'
import { PdfSource } from './source'

vi.mock('pdfjs-dist', () => import('pdfjs-dist/legacy/build/pdf.mjs'))

function make(bytes: Uint8Array, width = 4, wait = async () => {}) {
  const block = vi.fn(async (at: number) => {
    await wait()
    return bytes.slice(at, at + width)
  })
  const source = new PdfSource({ bytes: bytes.slice(0, width), size: bytes.length, width, block, cut: false, sha256: 'test' })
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

it('drops blocks ten seconds after their last use', async () => {
  vi.useFakeTimers()
  const { source, block } = make(new Uint8Array(8))
  try {
    await source.whole()
    for (let i = 0; i < 2; i++) {
      vi.advanceTimersByTime(9999)
      await source.whole()
    }
    expect(block).toHaveBeenCalledOnce()
    vi.advanceTimersByTime(10000)
    await source.whole()
    expect(block).toHaveBeenCalledTimes(2)
  } finally {
    source.close()
    vi.useRealTimers()
  }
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
    const tail = bytes.length - width
    // The rest is read ahead, and nothing may wait for it: here it never comes.
    if (!broken) block.mockImplementation((at) => (at === tail ? Promise.resolve(bytes.slice(at)) : new Promise(() => {})))
    const task = getDocument({ ...ranges(source, (error) => source.close(error)), verbosity: 0 })
    try {
      const pdf = await task.promise
      expect(pdf.numPages).toBe(3)
      const page = await pdf.getPage(1)
      expect((await page.getTextContent()).items).toContainEqual(expect.objectContaining({ str: 'Handbook, page 1.' }))
      if (broken) expect(1 + block.mock.calls.length).toBe(Math.ceil(bytes.length / width))
      else expect(block.mock.calls.length).toBeLessThanOrEqual(2)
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
    expect(read.mock.calls[0]!.slice(0, 2)).toEqual([0, bytes.length])
  } finally {
    await task.destroy()
  }
})
