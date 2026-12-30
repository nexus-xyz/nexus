import { expect, test, vi } from 'vitest'
import { setPlatform } from '@/services/platform'
import { connectFilm } from './port'

test('quick reopen serializes handoffs only for the same session and skips requests cancelled in line', async () => {
  const first = Promise.withResolvers<MessagePort | null>()
  const film = vi.fn<(session: string) => Promise<MessagePort | null>>().mockResolvedValue(null).mockReturnValueOnce(first.promise)
  setPlatform({ film } as never)
  const live = new AbortController()
  const gone = new AbortController()
  const pending = connectFilm('one', live.signal)
  const skipped = connectFilm('one', gone.signal)
  const next = connectFilm('one', live.signal)
  gone.abort()
  await connectFilm('two', live.signal)
  expect(film.mock.calls).toEqual([['one'], ['two']])
  first.resolve(null)
  await Promise.all([pending, skipped, next])
  expect(film.mock.calls).toEqual([['one'], ['two'], ['one']])
})
