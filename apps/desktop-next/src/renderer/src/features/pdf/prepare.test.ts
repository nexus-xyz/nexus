import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { drop, prepare, take } from './prepare'

const fake = vi.hoisted(() => ({
  prefetch: vi.fn(), call: vi.fn(), open: vi.fn(), close: vi.fn(), page: vi.fn(), transfer: vi.fn(),
}))
vi.mock('@/models/workbench/files', () => ({ prefetchPdfSource: fake.prefetch }))
vi.mock('@/services/platform', () => ({ call: fake.call }))
vi.mock('./file', () => ({ openPdf: fake.open }))

const bitmap = { close: vi.fn() }
const path = 'paper.pdf'
beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { devicePixelRatio: 2 })
  vi.stubGlobal('OffscreenCanvas', class {
    getContext() { return {} }
    transferToImageBitmap = fake.transfer
  })
  fake.transfer.mockReturnValue(bitmap)
  fake.prefetch.mockResolvedValue({ bytes: new Uint8Array(4), sha256: 'abc', size: 4 })
  fake.call.mockResolvedValue(null)
  fake.page.mockResolvedValue({
    getViewport: ({ scale }: { scale: number }) => ({ width: scale * 400, height: scale * 600 }),
    render: () => ({ promise: Promise.resolve() }),
  })
  fake.open.mockReturnValue({ pdf: Promise.resolve({ numPages: 5, getPage: fake.page }), close: fake.close })
})
afterEach(() => {
  drop(path)
  drop('other.pdf')
  vi.unstubAllGlobals()
  vi.useRealTimers()
  vi.clearAllMocks()
})

async function ready() {
  prepare('session', path, 800)
  await vi.dynamicImportSettled()
}

it('prepares a path once and hands its bitmap only to the matching digest once', async () => {
  await ready()
  prepare('session', path, 800)
  expect(fake.prefetch).toHaveBeenCalledTimes(1)
  expect(fake.page).toHaveBeenCalledWith(1)
  expect(fake.close).toHaveBeenCalledTimes(1)
  expect(take(path, 'changed')).toBeUndefined()
  expect(take(path, 'abc')).toBe(bitmap)
  expect(take(path, 'abc')).toBeUndefined()
  expect(bitmap.close).not.toHaveBeenCalled()
})

it('closes an unused bitmap after two seconds', async () => {
  await ready()
  vi.advanceTimersByTime(1999)
  expect(bitmap.close).not.toHaveBeenCalled()
  vi.advanceTimersByTime(1)
  expect(bitmap.close).toHaveBeenCalledOnce()
  expect(take(path, 'abc')).toBeUndefined()
})

it('drops the previous bitmap when another path is prepared', async () => {
  await ready()
  prepare('session', 'other.pdf', 800)
  expect(bitmap.close).toHaveBeenCalledOnce()
  expect(take(path, 'abc')).toBeUndefined()
})

it('uses the saved page and skips a position partway down it', async () => {
  fake.call.mockResolvedValueOnce({ spot: { page: 3, down: 0 } })
  await ready()
  expect(fake.page).toHaveBeenCalledWith(3)
  drop(path)
  fake.call.mockResolvedValueOnce({ spot: { page: 3, down: 0.4 } })
  await ready()
  expect(take(path, 'abc')).toBeUndefined()
})

it('skips rendering above the byte limit', async () => {
  fake.prefetch.mockResolvedValueOnce({ size: 64 * 1024 ** 2 + 1 })
  await ready()
  expect(fake.open).not.toHaveBeenCalled()
})

it('stops a pending document when the reader opens before the bitmap is ready', async () => {
  let finish!: (pdf: object) => void
  const pdf = new Promise((resolve) => { finish = resolve })
  fake.open.mockReturnValueOnce({ pdf, close: fake.close })
  await ready()
  expect(take(path, 'abc')).toBeUndefined()
  expect(fake.close).toHaveBeenCalledOnce()
  finish({ numPages: 1, getPage: fake.page })
  await pdf
  expect(fake.page).not.toHaveBeenCalled()
})
