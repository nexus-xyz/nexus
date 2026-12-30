import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { notify, useNotices } from '@/models/notices'
import { printPdf, type Job } from './print'

const { call } = vi.hoisted(() => ({ call: vi.fn() }))
vi.mock('@/services/platform', () => ({ call }))
vi.mock('@/services/query', () => ({ queryClient: {} }))
const sheet = { width: 612, height: 792, data: new Uint8Array([42]) }
const notices = () => useNotices.getState()
beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('window', new EventTarget())
  vi.stubGlobal('document', { hasFocus: () => true })
  vi.stubGlobal('navigator', { locks: { request: (_name: string, _: unknown, run: (lock: object) => void) => run({}) } })
  call.mockImplementation((_, m) => Promise.resolve(m.kind === 'page' ? 'ready' : 'printed'))
})
afterEach(() => {
  useNotices.setState([], true)
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

function book() {
  const next = Promise.withResolvers<void>()
  const last = Promise.withResolvers<void>()
  const job: Job = { pages: 2, async draw(send) {
    await next.promise
    await send(1, sheet)
    await last.promise
    await send(2, sheet)
  } }
  const done = printPdf('a.pdf', async () => job)
  return { done, next, last }
}

it('keeps one notice and one Cancel button while the page number changes', async () => {
  const { next, done } = book()
  const id = notices()[0]!.id
  expect(notices()[0]).toMatchObject({ title: 'Printing…', stays: true })
  await vi.advanceTimersByTimeAsync(250)
  expect(notices()[0]?.action).toBeUndefined()
  await vi.advanceTimersByTimeAsync(1000)
  expect(notices()).toMatchObject([{ id, description: 'Page 1 of 2', action: { label: 'Cancel' } }])
  next.resolve()
  await vi.advanceTimersByTimeAsync(0)
  expect(notices()).toMatchObject([{ id, description: 'Page 2 of 2', action: { label: 'Cancel' } }])
  notices()[0]!.action!.run()
  await done
  expect(notices()).toEqual([])
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
})

it('cancels with Escape before the first page is drawn', async () => {
  const { done } = book()
  await vi.advanceTimersByTimeAsync(1100)
  const escape = Object.assign(new Event('keydown', { cancelable: true }), { key: 'Escape' })
  window.dispatchEvent(escape)
  expect(escape.defaultPrevented).toBe(true)
  await done
  expect(call).not.toHaveBeenCalled()
  expect(notices()).toEqual([])
})

it('leaves cancellation to the system once the dialog starts', async () => {
  const dialog = Promise.withResolvers<string>()
  call.mockImplementation((_, m) => m.kind === 'page' ? Promise.resolve('ready') : dialog.promise)
  const { next, last, done } = book()
  await vi.advanceTimersByTimeAsync(1100)
  const cancel = notices()[0]!.action!.run
  next.resolve()
  last.resolve()
  await vi.advanceTimersByTimeAsync(0)
  expect(notices()[0]?.title).toBe('Printing…')
  expect(notices()[0]?.action).toBeUndefined()
  expect(notices()[0]?.description).toBeUndefined()
  cancel()
  dialog.resolve('canceled')
  await done
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'page', 'finish'])
  expect(notices()).toEqual([])
})

it('can cancel during the last decode, even when an acknowledgement arrives later', async () => {
  const decode = Promise.withResolvers<string>()
  call.mockImplementation((_, m) => m.kind === 'page' && m.page === 2 ? decode.promise : Promise.resolve('ready'))
  const { next, last, done } = book()
  next.resolve()
  last.resolve()
  await vi.advanceTimersByTimeAsync(80_000)
  expect(notices()[0]?.description).toBe('Page 2 of 2')
  notices()[0]!.action!.run()
  await done
  decode.resolve('ready')
  await vi.advanceTimersByTimeAsync(0)
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'page', 'cancel'])
  expect(notices()).toEqual([])
})

it('does not bring back a dismissed notice when the next page arrives', async () => {
  const { next, last, done } = book()
  await vi.advanceTimersByTimeAsync(1500)
  useNotices.setState([], true)
  next.resolve()
  await vi.advanceTimersByTimeAsync(0)
  expect(notices()).toEqual([])
  last.resolve()
  await done
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'page', 'finish'])
})

it('keeps Cancel reachable when three more notices arrive, without displacing the newest one', async () => {
  const { done } = book()
  await vi.advanceTimersByTimeAsync(1100)
  const id = notices()[0]!.id
  for (const title of ['One', 'Two', 'Three', 'Four']) notify(title)
  expect(notices().map(item => item.title)).toEqual(['Printing…', 'Three', 'Four'])
  expect(notices()[0]!.id).toBe(id)
  notices()[0]!.action!.run()
  await done
  expect(notices().map(item => item.title)).toEqual(['Three', 'Four'])
})

it('resumes after focus returns inside a frame without a focus event in its parent', async () => {
  vi.stubGlobal('document', { hasFocus: () => false })
  const { next, last, done } = book()
  next.resolve()
  last.resolve()
  await vi.advanceTimersByTimeAsync(2000)
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'page'])
  vi.stubGlobal('document', { hasFocus: () => true })
  await vi.advanceTimersByTimeAsync(500)
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'page', 'finish'])
  await done
  expect(vi.getTimerCount()).toBe(0)
})
