import { expect, test, vi } from 'vitest'
import { queryClient } from '@/services/query'
import { encode } from './bytes'
import { assemble, prefetchFile, readFile, TEXT_LIMIT, filesView, saveDraft, setDraft } from './files'

const write = vi.hoisted(() => ({ answer: () => {} }))
const read = vi.hoisted(() => vi.fn<(args: { offset: number; length?: number }) => unknown>())
vi.mock('../change', () => ({
  inSession: (_session: string, name: string, args: { offset: number }) => name === 'readSessionFile'
    ? read(args)
    : new Promise((done) => (write.answer = () => done({ sha256: 'new', size: 5 }))),
}))
vi.mock('./server', () => ({
  limit: (_: string, __: string, most: number) => most,
  offers: () => true,
  serverOf: () => 'local',
}))
vi.mock('@/services/core', () => ({ newKey: () => 'k' }))

test('what is typed while the file saves stays unsaved, on top of what was saved', async () => {
  setDraft('s', 'a.txt', { text: 'FIRST', base: '', baseSha256: 'old' })
  const saving = saveDraft('s', 'a.txt')
  setDraft('s', 'a.txt', { text: 'FIRST more', base: '', baseSha256: 'old' })
  write.answer()
  await saving
  expect(filesView('s').drafts['a.txt']).toEqual({ text: 'FIRST more', base: 'FIRST', baseSha256: 'new' })

  const again = saveDraft('s', 'a.txt')
  write.answer()
  await again
  expect(filesView('s').drafts['a.txt']).toBeUndefined()
})

function range(bytes: Uint8Array, offset: number, length: number, sha256 = 'a') {
  const end = offset + length
  return {
    encoding: 'base64', content: encode(bytes.subarray(offset, end)), size: bytes.length, sha256,
    nextOffset: end < bytes.length ? end : null,
  }
}

test('puts out-of-order PDF ranges in byte order and skips text', async () => {
  const bytes = new TextEncoder().encode('abcdefghijklmnop')
  const replies: number[] = []
  read.mockImplementation(async ({ offset, length = 5 }) => {
    if (offset === 5) await Promise.resolve()
    replies.push(offset)
    return range(bytes, offset, length)
  })
  const file = await readFile('s', 'book.PDF')
  expect(replies).toEqual([0, 10, 15, 5])
  expect(file.bytes).toEqual(bytes)
  expect(file.text).toBeUndefined()
  expect(file.cut).toBe(false)
})

test('reads a 100 MiB PDF in full', async () => {
  const size = 100 * 1024 ** 2
  const chunk = 512 * 1024
  const content = encode(new Uint8Array(chunk).fill(255))
  read.mockImplementation(({ offset }) => ({
    encoding: 'base64', content, size, sha256: 'a', nextOffset: offset + chunk < size ? offset + chunk : null,
  }))
  const file = await readFile('s', 'book.pdf')
  expect(file.cut).toBe(false)
  expect(file.bytes.length).toBe(size)
  expect(file.bytes.at(-1)).toBe(255)
})

test('cuts a 3 GiB PDF before allocating a preview buffer or fetching more ranges', async () => {
  const size = 3 * 1024 ** 3
  read.mockClear().mockReturnValueOnce({ encoding: 'base64', content: '/w==', size, sha256: 'a', nextOffset: 1 })
  vi.stubGlobal('Uint8Array', new Proxy(Uint8Array, {
    construct(target, args) {
      if (args[0] > 1) throw new Error('Unexpected preview allocation')
      return Reflect.construct(target, args)
    },
  }))
  try {
    const file = await readFile('s', 'book.pdf')
    expect(file.cut).toBe(true)
    expect(file.size).toBe(size)
    expect(read).toHaveBeenCalledTimes(1)
  } finally {
    vi.unstubAllGlobals()
  }
})

test('keeps at most eight ranges in flight', async () => {
  const bytes = new Uint8Array(43)
  let pending = 0
  let peak = 0
  let requests = 0
  read.mockImplementation(async ({ offset, length = 1 }) => {
    requests++
    peak = Math.max(peak, ++pending)
    await new Promise((resolve) => setTimeout(resolve, 2))
    pending--
    return range(bytes, offset, length)
  })
  vi.useFakeTimers()
  try {
    const start = Date.now()
    const reading = readFile('s', 'book.pdf')
    await vi.runAllTimersAsync()
    await reading
    expect(Date.now() - start).toBe(14)
  } finally {
    vi.useRealTimers()
  }
  expect(peak).toBe(8)
  expect(requests).toBe(43)
})

test('starts over once when the fifth range changes', async () => {
  let starts = 0
  read.mockImplementation(({ offset }) => {
    if (!offset) starts++
    const version = starts === 1 && offset !== 4 ? 1 : 2
    return range(new Uint8Array(12).fill(version), offset, 1, String(version))
  })
  const file = await readFile('s', 'book.pdf')
  expect(starts).toBe(2)
  expect(file.bytes).toEqual(new Uint8Array(12).fill(2))
  expect(file.sha256).toBe('2')
})

test('reads text sequentially at UTF-8 boundaries', async () => {
  const offsets: number[] = []
  const parts = new Map([[0, 'ab'], [2, '€'], [5, 'xyz']])
  read.mockImplementation(({ offset }) => {
    offsets.push(offset)
    const content = parts.get(offset)!
    const end = offset + new TextEncoder().encode(content).length
    return { encoding: 'utf8', content, size: 8, sha256: 'a', nextOffset: end < 8 ? end : null }
  })
  expect((await readFile('s', 'a.txt')).text).toBe('ab€xyz')
  expect(offsets).toEqual([0, 2, 5])
})

test('fills a short UTF-8 range inside a binary file', async () => {
  const bytes = Uint8Array.of(255, 255, 65, 226, 130, 172)
  read.mockImplementation(({ offset, length = 2 }) => offset === 2
    ? { encoding: 'utf8', content: 'A', size: 6, sha256: 'a', nextOffset: 3 }
    : range(bytes, offset, length))
  expect((await readFile('s', 'book.pdf')).bytes).toEqual(bytes)
})

test('cuts a binary preview at the byte limit', async () => {
  const bytes = new Uint8Array(TEXT_LIMIT + 10)
  read.mockImplementation(({ offset, length = 600_000 }) => range(bytes, offset, length))
  const file = await readFile('s', 'a.bin')
  expect(file.cut).toBe(true)
  expect(file.bytes.length).toBe(TEXT_LIMIT)
  expect(file.size).toBe(bytes.length)
})

test('assembles ordered transport frames', () => {
  const bytes = Uint8Array.of(1, 2, 3, 4, 5)
  expect(assemble([0, 3].map((offset) => JSON.stringify({ result: range(bytes, offset, 3) })))).toEqual(bytes)
})

test('stops scheduling ranges after a read fails', async () => {
  const bytes = new Uint8Array(40)
  let release!: () => void
  const pending = new Promise<void>((resolve) => { release = resolve })
  const offsets: number[] = []
  read.mockImplementation(async ({ offset }) => {
    offsets.push(offset)
    if (offset === 1) throw new Error('Offline')
    if (offset) await pending
    return range(bytes, offset, 1)
  })
  await expect(readFile('s', 'book.pdf')).rejects.toThrow('Offline')
  release()
  await new Promise((resolve) => setTimeout(resolve, 0))
  expect(offsets).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8])
})

test('reuses a prefetched PDF and drops it after five seconds without an observer', async () => {
  vi.useFakeTimers()
  const key = ['workbench', 's', 'files', 'file', 'hover.pdf']
  try {
    read.mockClear().mockReturnValue(range(Uint8Array.of(1), 0, 1))
    const file = await prefetchFile('s', 'hover.pdf')
    vi.advanceTimersByTime(4_999)
    expect(await prefetchFile('s', 'hover.pdf')).toBe(file)
    expect(read).toHaveBeenCalledOnce()
    expect(queryClient.getQueryData(key)).toBe(file)
    vi.advanceTimersByTime(1)
    expect(queryClient.getQueryState(key)).toBeUndefined()
  } finally {
    queryClient.removeQueries({ queryKey: key })
    vi.useRealTimers()
  }
})

test('keeps the reader input on a matching refetch and replaces it on a changed hash', async () => {
  const { prefetchPdfSource } = await import('./files')
  const key = ['workbench', 's', 'files', 'file', 'open.pdf']
  const bytes = new Uint8Array(512 * 1024 + 1)
  let hash = 'a'
  read.mockClear().mockImplementation(({ offset, length }) => range(bytes, offset, length!, hash))
  const first = await prefetchPdfSource('s', 'open.pdf')
  expect(read).toHaveBeenCalledOnce()
  expect(first.bytes.length).toBe(512 * 1024)
  const refetch = async () => {
    await queryClient.invalidateQueries({ queryKey: key })
    await prefetchPdfSource('s', 'open.pdf')
    return queryClient.getQueryData([...key, 'pdf'])
  }
  expect(await refetch()).toBe(first)
  hash = 'b'
  expect(await refetch()).not.toBe(first)
  queryClient.removeQueries({ queryKey: key })
})

test('rejects a later PDF block with a changed hash or size', async () => {
  const { pdfHead } = await import('./files')
  const bytes = new Uint8Array(512 * 1024 + 1)
  for (const change of [{ sha256: 'b' }, { size: bytes.length + 1 }]) {
    read.mockImplementation(({ offset, length }) => ({ ...range(bytes, offset, length!), ...(offset && change) }))
    const head = await pdfHead('s', 'open.pdf')
    await expect(head.block(head.width)).rejects.toMatchObject({ kind: 'changed' })
  }
})

test('finishes a short UTF-8 head and rejects an empty answer', async () => {
  const { pdfHead } = await import('./files')
  const bytes = new TextEncoder().encode('€X')
  read.mockImplementation(({ offset }) => offset ? range(bytes, offset, 1) :
    { encoding: 'utf8', content: '€', size: 4, sha256: 'a', nextOffset: 3 })
  expect((await pdfHead('s', 'open.pdf')).bytes).toEqual(bytes)
  read.mockReturnValue(range(bytes, 0, 0))
  await expect(pdfHead('s', 'open.pdf')).rejects.toThrow('no data')
})

test('reads beyond the text limit only when opening a notebook, never on hover', async () => {
  const head = ' '.repeat(TEXT_LIMIT)
  read.mockImplementation(({ offset }) => ({
    encoding: 'utf8', content: offset ? '{}' : head, size: TEXT_LIMIT + 2, sha256: 'a', nextOffset: offset ? null : TEXT_LIMIT,
  }))
  read.mockClear()
  const peek = await prefetchFile('s', 'report.IPYNB')
  expect(read).toHaveBeenCalledOnce()
  expect(peek.text?.length).toBe(TEXT_LIMIT)
  expect(peek.cut).toBe(true)
  const notebook = await readFile('s', 'report.IPYNB', 'open')
  expect(notebook.text?.endsWith('{}')).toBe(true)
  expect(notebook.cut).toBe(false)
  const json = await readFile('s', 'report.json', 'open')
  expect(json.text?.length).toBe(TEXT_LIMIT)
  expect(json.cut).toBe(true)
})

test('stops after the source prefix when a notebook exceeds the preview limit', async () => {
  read.mockClear().mockReturnValueOnce({
    encoding: 'utf8', content: ' '.repeat(TEXT_LIMIT), size: 64 * 1024 ** 2 + 1, sha256: 'a', nextOffset: TEXT_LIMIT,
  })
  const notebook = await readFile('s', 'report.ipynb', 'open')
  expect(notebook.cut).toBe(true)
  expect(notebook.text?.length).toBe(TEXT_LIMIT)
  expect(read).toHaveBeenCalledOnce()
})
