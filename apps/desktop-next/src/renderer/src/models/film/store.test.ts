import { expect, test, vi } from 'vitest'
import type { FilmState } from '@shared/contract'
import { resetScope } from '../scope'
import { useFilms, watchFilm } from './store'

const api = vi.hoisted(() => ({
  listeners: new Set<(film: FilmState) => void>(),
  call: vi.fn<() => Promise<FilmState | null>>(),
}))
vi.mock('@/services/platform', () => ({
  call: api.call,
  on: (_: string, fn: (film: FilmState) => void) => {
    api.listeners.add(fn)
    return () => api.listeners.delete(fn)
  },
}))

const filmState = (session: string, overrides: Partial<FilmState> = {}): FilmState => ({
  session,
  none: null,
  projects: [],
  project: null,
  compositions: [],
  open: null,
  revision: null,
  building: false,
  problem: null,
  timeline: null,
  versions: [],
  showing: null,
  exporting: null,
  noExport: null,
  ...overrides,
})

test('viewers share one watch and a delayed initial answer cannot overwrite a push', async () => {
  const first = Promise.withResolvers<FilmState>()
  api.call.mockResolvedValue(null).mockReturnValueOnce(first.promise)
  const leave = watchFilm('one')
  const close = watchFilm('one')
  expect(api.call).toHaveBeenCalledTimes(1)
  const current = filmState('one', { revision: 'r1', showing: '2' })
  api.listeners.forEach((fn) => {
    fn(current)
    fn(filmState('two', { none: { why: 'missing', needs: ['remotion'] } }))
  })
  first.resolve(filmState('one', { building: true }))
  await first.promise
  await Promise.resolve()
  leave()
  expect(useFilms.getState().one).toBe(current)
  expect(useFilms.getState().two).toBeUndefined()
  close()
  expect(api.listeners.size).toBe(0)
  expect(useFilms.getState().one).toBeUndefined()
  expect(api.call).toHaveBeenLastCalledWith('app.film.watch', { session: 'one', on: false })
})

test('a previous account cannot fill or stop a new watch for the same session', async () => {
  const first = Promise.withResolvers<FilmState>()
  api.call.mockResolvedValue(null).mockReturnValueOnce(first.promise)
  const leave = watchFilm('one')
  resetScope()
  const current = filmState('one', { none: { why: 'ask' } })
  api.call.mockResolvedValueOnce(current)
  const close = watchFilm('one')
  leave()
  first.resolve(filmState('one', { revision: 'r1', showing: '2' }))
  await first.promise
  await Promise.resolve()
  expect(useFilms.getState().one).toBe(current)
  expect(api.listeners.size).toBe(1)
  close()
})
