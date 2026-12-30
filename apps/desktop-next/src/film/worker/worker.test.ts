import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import type { FromWorker } from '../../shared/film/messages'
import { worker } from './worker'

const fake = vi.hoisted(() => ({
  list: vi.fn(async () => [{ id: 'Movie', width: 100, height: 100, fps: 30, duration: 30 }]),
  close: vi.fn(),
  stop: vi.fn(),
  compile: vi.fn(),
  change: (_path: string) => {},
}))

vi.mock('./build', () => ({
  builder: () => ({ list: fake.list, compile: fake.compile, close: fake.close, files: () => [], focus: () => [], assetFiles: () => [], assets: 'public' }),
}))
vi.mock('./watch', () => ({
  watching: (_folder: string, change: (path: string) => void) => {
    fake.change = change
    return { update: () => {}, close: fake.stop }
  },
}))

it('drops an obsolete error, coalesces saves, and closes during a build without replying', async () => {
  const messages: FromWorker[] = []
  const done = vi.fn()
  const receive = worker((message) => messages.push(message), done)
  let fail!: (error: Error) => void
  let finish!: (result: null) => void
  const first = new Promise<null>((_, reject) => { fail = reject })
  const last = new Promise<null>((resolve) => { finish = resolve })
  fake.compile.mockReturnValueOnce(first).mockResolvedValueOnce(null).mockReturnValueOnce(last)
  receive({ kind: 'open', folder: join(tmpdir(), 'sample'), cache: join(tmpdir(), 'cache') })
  await vi.waitFor(() => expect(fake.compile).toHaveBeenCalledOnce())
  for (let i = 0; i < 20; i++) fake.change('src/Clip.tsx')
  fail(Error('superseded'))
  await vi.waitFor(() => expect(messages.at(-1)).toEqual({ kind: 'none', why: 'no-film' }))
  expect(fake.compile).toHaveBeenCalledTimes(2)
  expect(messages.map((item) => item.kind)).toEqual(['building', 'compositions', 'building', 'none'])
  receive({ kind: 'choose', composition: 'Next' })
  receive({ kind: 'close' })
  finish(null)
  await vi.waitFor(() => expect(done).toHaveBeenCalledOnce())
  expect(fake.stop).toHaveBeenCalledOnce()
  expect(fake.close).toHaveBeenCalledOnce()
  expect(messages.at(-1)?.kind).toBe('building')
})

it('announces a choice before building and ignores repeated choices', async () => {
  vi.clearAllMocks()
  const first = { id: 'Movie', width: 100, height: 100, fps: 30, duration: 30 }
  fake.list.mockResolvedValueOnce([first, { ...first, id: 'Next' }])
  fake.compile.mockResolvedValue(null)
  const messages: FromWorker[] = []
  const done = vi.fn()
  const receive = worker((message) => messages.push(message), done)
  receive({ kind: 'open', folder: join(tmpdir(), 'sample'), cache: join(tmpdir(), 'cache') })
  await vi.waitFor(() => expect(messages.at(-1)?.kind).toBe('compositions'))
  expect(fake.compile).not.toHaveBeenCalled()
  receive({ kind: 'choose', composition: 'Next' })
  receive({ kind: 'choose', composition: 'Next' })
  await vi.waitFor(() => expect(messages.at(-1)?.kind).toBe('none'))
  expect(fake.compile).toHaveBeenCalledOnce()
  expect(fake.list).toHaveBeenCalledOnce()
  receive({ kind: 'close' })
  await vi.waitFor(() => expect(done).toHaveBeenCalledOnce())
})

it('publishes a usable preview and warning and acknowledges repairs to the last good revision', async () => {
  vi.clearAllMocks()
  const composition = { id: 'Movie', width: 100, height: 100, fps: 30, duration: 30 }
  const built = {
    revision: 'abc12345', composition, assets: 'public', inputs: [], scenes: null, sounds: null,
    film: '1234567890abcdef.js', vendor: 'fedcba0987654321.js', css: null,
  }
  const preview = { built, list: [composition], warning: 'Check Movie.film.json.' }
  fake.compile.mockResolvedValueOnce(preview).mockRejectedValueOnce(Error('Broken edit')).mockResolvedValueOnce(preview)
  const messages: FromWorker[] = []
  const done = vi.fn()
  const receive = worker((message) => messages.push(message), done)
  receive({ kind: 'open', folder: join(tmpdir(), 'movie'), cache: join(tmpdir(), 'movie-cache') })
  await vi.waitFor(() => expect(messages.at(-1)).toMatchObject({ kind: 'problem', problem: { text: preview.warning } }))
  expect(messages.at(-2)).toEqual({ kind: 'built', built })
  fake.change('src/Movie.tsx')
  await vi.waitFor(() => expect(messages.at(-1)).toMatchObject({ kind: 'problem', problem: { text: 'Broken edit' } }))
  expect(fake.compile).toHaveBeenCalledTimes(2)
  fake.change('src/Title.tsx')
  await vi.waitFor(() => expect(messages.filter((item) => item.kind === 'built')).toHaveLength(2))
  expect(fake.compile).toHaveBeenLastCalledWith('Movie', ['src/Movie.tsx', 'src/Title.tsx'], expect.any(AbortSignal))
  receive({ kind: 'close' })
  await vi.waitFor(() => expect(done).toHaveBeenCalledOnce())
})
