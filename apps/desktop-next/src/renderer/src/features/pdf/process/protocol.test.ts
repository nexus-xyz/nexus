import { expect, it, vi } from 'vitest'
import { access } from './access'
import { fromPane, fromReader, validAnswer } from './protocol'

const invoke = vi.hoisted(() => vi.fn())
vi.mock('@/services/platform', () => ({ call: invoke }))
const key = '4-' + 'a'.repeat(32)
vi.mock('../read/alias', () => ({ cachedIdentity: async () => ({ key }) }))
const source = { size: 12, width: 4, cut: false, bytes: new Uint8Array(4), sha256: 'abc', block: vi.fn() }
const request = (method: string, params = {}) => ({ kind: 'call', id: 1, method, params })

it('refuses malformed reader messages before dispatch', () => {
  const dispatch = vi.fn()
  for (const message of [null, {}, { kind: 'openOutside', path: '/other' }, { kind: 'failed', error: 'private' },
    { kind: 'drawn', pages: 'x' }, { kind: 'pong', id: 1 }, { kind: 'state', idle: 1 }, { kind: 'key', event: {} },
    { kind: 'picture', visit: {}, label: 'PDF' }, { kind: 'notice', title: 2, tone: 'error' }, { kind: 'ask', words: [] },
    { kind: 'link', url: 'javascript:alert(1)' }, { kind: 'link', url: 'https://a:b@example.org' },
    ...[-1, 0, 1, 12, NaN, '4'].map(offset => ({ kind: 'block', id: 1, offset })),
    request('app.pdf.picture'), request('app.openExternal'), request('app.pdf.reading', { file: 'other' }),
    request('app.pdf.keepReading', { reading: [] }), request('app.pdf.cacheGet', { key, part: '../', version: 1 }),
    request('app.pdf.cachePut', { key, part: 'index', version: 1, bytes: [] }), request('app.pdf.notes', { key, path: 'other' }),
    request('app.pdf.keepNotes', { key, notes: [false] }), request('app.pdf.imports', { key: 1 }),
    request('app.pdf.keepImports', { key, imported: [false], notNow: true }), request('app.pdf.ocr', { key, page: 1 }),
    request('app.saveFile', { name: '../a.pdf', data: '' })]) {
    if (fromReader(message, source)) dispatch(message)
  }
  expect(dispatch).not.toHaveBeenCalled()
  expect(fromReader({ kind: 'link', url: 'https://example.org' }, source)).toBe(true)
})

it('binds ranges, notes and reading positions to the open file', async () => {
  const run = access(source, 'here.pdf')
  await run({ kind: 'block', id: 1, offset: 4 })
  expect(source.block).toHaveBeenCalledWith(4)
  await run({ kind: 'call', method: 'app.pdf.reading', id: 2, params: {} })
  await run({ kind: 'call', method: 'app.pdf.notes', id: 3, params: { key } })
  expect(invoke.mock.calls).toEqual([['app.pdf.reading', { file: 'here.pdf' }], ['app.pdf.notes', { key, file: 'here.pdf' }]])
  await expect(run({ kind: 'call', method: 'app.pdf.imports', id: 4, params: { key: '4-' + 'b'.repeat(32) } })).rejects.toThrow()
  await expect(run({ kind: 'call', method: 'app.pdf.cacheGet', id: 5, params: { key: 'sha-other', part: 'alias' } })).rejects.toThrow()
  expect(invoke).toHaveBeenCalledTimes(2)
})

it('rejects malformed parent commands and mismatched replies', () => {
  for (const message of [null, { kind: 'open', source }, { kind: 'source', source: [] }, { kind: 'theme', look: null },
    { kind: 'input', focus: true, events: [{}] }, { kind: 'quote', quote: { page: 0 } }, { kind: 'answer', id: 0, ok: true },
    ...['rest', 'end', 'ping'].map(kind => ({ kind, file: 'other' }))]) expect(fromPane(message)).toBe(false)
  for (const method of ['block', 'app.pdf.cacheGet', 'app.pdf.notes', 'app.pdf.imports', 'app.pdf.ocr', 'app.saveFile']) {
    expect(validAnswer(method, 'bad')).toBe(false)
  }
})
