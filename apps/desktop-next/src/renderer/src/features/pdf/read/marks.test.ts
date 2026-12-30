import type { PDFDocumentProxy } from 'pdfjs-dist'
import { afterEach, expect, it, vi } from 'vitest'
import { afterFirstPaint, marksByWindow, marksIn } from './marks'

function documentWithMarks(read: (page: number) => void) {
  return {
    numPages: 100,
    async getPage(page: number) {
      read(page)
      return {
        getViewport: () => ({ convertToViewportPoint: (x: number, y: number) => [x, y] }),
        getAnnotations: async () => [3, 90].includes(page) ? [{ id: String(page), subtype: 'Text', rect: [1, 2, 3, 4], contentsObj: { str: 'note' } }] : [],
      }
    },
  } as unknown as PDFDocumentProxy
}

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

it('finds marks on pages 3 and 90 in two ranges and yields every eight milliseconds', async () => {
  vi.useFakeTimers()
  const yields: number[] = []
  const pdf = documentWithMarks(() => vi.advanceTimersByTime(2))
  vi.stubGlobal('requestIdleCallback', (done: () => void) => {
    yields.push(performance.now())
    done()
  })
  const near = await marksIn(pdf, undefined, { to: 4 })
  expect(near.map((mark) => mark.page)).toEqual([3])
  const far = await marksIn(pdf, undefined, { from: 5 })
  expect(far.map((mark) => mark.page)).toEqual([90])
  expect(yields).toEqual(Array.from({ length: 23 }, (_, i) => 16 + i * 8))
})

it('reads the window first and stops before the next idle range on close', async () => {
  vi.useFakeTimers()
  vi.stubGlobal('requestIdleCallback', undefined)
  const pages: number[] = []
  let closed = false
  const batches = marksByWindow(documentWithMarks((page) => pages.push(page)), () => closed, [89, 90])
  expect((await batches.next()).value).toMatchObject([{ page: 90 }])
  expect(pages).toEqual([87, 88, 89, 90, 91, 92])
  const before = batches.next()
  await vi.runAllTimersAsync()
  expect((await before).value).toMatchObject([{ page: 3 }])
  closed = true
  expect((await batches.next()).done).toBe(true)
  expect(pages).toHaveLength(92)
})

it('reads no page while it has to rest', async () => {
  const pages: number[] = []
  let go = () => {}
  let flying: Promise<void> | undefined
  const pdf = documentWithMarks((page) => {
    pages.push(page)
    if (page === 88) flying = new Promise((done) => (go = done))
  })
  const near = marksByWindow(pdf, () => false, [89, 90], () => flying).next()
  await new Promise((done) => setTimeout(done))
  expect(pages).toEqual([87, 88])
  flying = undefined
  go()
  expect((await near).value).toMatchObject([{ page: 90 }])
  expect(pages).toEqual([87, 88, 89, 90, 91, 92])
})

it('protects the first two seconds and a full second after a slow first paint', async () => {
  vi.useFakeTimers()
  const ready = vi.fn()
  void afterFirstPaint(0).then(ready)
  await vi.advanceTimersByTimeAsync(1500)
  void afterFirstPaint(0).then(ready)
  await vi.advanceTimersByTimeAsync(499)
  expect(ready).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(1)
  expect(ready).toHaveBeenCalledTimes(1)
  await vi.advanceTimersByTimeAsync(499)
  expect(ready).toHaveBeenCalledTimes(1)
  await vi.advanceTimersByTimeAsync(1)
  expect(ready).toHaveBeenCalledTimes(2)
})
