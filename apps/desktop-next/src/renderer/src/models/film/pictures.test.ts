import { expect, test, vi } from 'vitest'
import type { FilmPicture } from '@shared/contract'
import { Pictures } from './pictures'

test('scrolling a partially loaded sheet requests only newly exposed cells and never substitutes a nearby frame', async () => {
  const first = Promise.withResolvers<FilmPicture[]>()
  const load = vi.fn(async (frames: number[]): Promise<FilmPicture[]> => frames.map((frame) => ({ frame, url: String(frame) }))).mockImplementationOnce(() => first.promise)
  const pictures = new Pictures(load)
  const stale = vi.fn()
  const redraw = vi.fn()
  pictures.show([0, 20, 40], stale)()
  pictures.show([20, 40, 60], redraw)
  expect(load.mock.calls).toEqual([[[0, 20, 40]], [[60]]])
  first.resolve([{ frame: 20, url: 'image' }, { frame: 40, url: null }, { frame: 60, url: 'wrong' }])
  await first.promise
  await Promise.resolve()
  expect(pictures.get(20)).toBe('image')
  expect(pictures.get(40)).toBeUndefined()
  expect(pictures.get(60)).toBe('60')
  expect(stale).not.toHaveBeenCalled()
  expect(redraw).toHaveBeenCalled()
})

test('a dense film keeps only two batches in flight and drops unseen work on zoom', async () => {
  const wait = Promise.withResolvers<FilmPicture[]>()
  const load = vi.fn((_frames: number[]) => wait.promise)
  const pictures = new Pictures(load)
  const leave = pictures.show(Array.from({ length: 300 }, (_, i) => i), vi.fn())
  expect(load.mock.calls.flat(2)).toHaveLength(24)
  leave()
  pictures.show([980, 1000], vi.fn())
  wait.resolve([])
  await wait.promise
  await Promise.resolve()
  expect(load.mock.calls.slice(2)).toEqual([[[980, 1000]]])
})
