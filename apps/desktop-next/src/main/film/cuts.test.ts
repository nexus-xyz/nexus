import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { FilmState, FilmVersion } from '@shared/contract'
import type { FilmBuilt } from '@shared/film/messages'
import type { Film } from './film'
import { answer } from './scheme'

vi.mock('electron', () => ({ app: { getPath: () => '/nowhere' }, utilityProcess: {} }))
vi.mock('../log', () => ({ log: vi.fn() }))
const { cutsOf } = await import('./cuts')
const { empty } = await import('./state')

const build = (revision: string, id = 'Film') => ({
  revision, assets: 'public', inputs: [], scenes: null, sounds: null, css: null, film: 'a.js', vendor: 'b.js',
  composition: { id, duration: 10, fps: 30, width: 320, height: 180 },
}) satisfies FilmBuilt
const version = (id: string): FilmVersion => ({ id, at: 1, number: 1, composition: 'Film', can: 'restore' })

function setup(restores = false) {
  let state: FilmState = { ...empty('session'), revision: 'one' }
  let built: FilmBuilt | null = build('one')
  const stop = new AbortController()
  const used = new Map<string, string[]>()
  const film = {
    session: 'session', scope: null, folder: '/nowhere', cache: '/nowhere', signal: stop.signal,
    get state() { return state },
    get built() { return built },
    picture: vi.fn(), sheet: vi.fn(), choose: vi.fn(), showParts: vi.fn(),
    assetsUsed: (revision: string) => used.get(revision) ?? [],
    settled: async () => {
      while (state.building) await new Promise((resolve) => setTimeout(resolve, 25))
      return true
    },
    change: (patch: Partial<FilmState>) => { state = { ...state, ...patch } },
  } satisfies Film
  const store = {
    recover: vi.fn(async (): Promise<string[]> => []),
    list: vi.fn(async () => [version('v1')]),
    keepVersion: vi.fn(async () => version('v1')),
    showVersion: vi.fn(async (id: string) => ({ built: build('old-' + id), parts: new Map([['a.js', '/kept/a']]), files: new Map<string, string>() })),
    changes: vi.fn(async () => []),
    restore: vi.fn(async () => ({ done: true, text: null })),
    undoRestore: vi.fn(async () => ({ done: true, text: null })),
  }
  return { film, store, used, stop, cuts: cutsOf(film, store, restores), edit: (next: FilmBuilt | null) => { built = next }, state: () => state }
}

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

it('keeps one version of the film before the first edit, and none for later pictures', async () => {
  const { cuts, film, store, edit } = setup()
  await cuts.drawn(film.built!)
  edit(build('two'))
  await cuts.drawn(film.built!)
  expect(store.keepVersion).toHaveBeenCalledOnce()
})

it('lists the versions again when the session emptied the list', async () => {
  const { cuts, film, store, state } = setup()
  await cuts.drawn(film.built!)
  film.change({ versions: [] })
  await cuts.drawn(film.built!)
  expect(state().versions.map((one) => one.id)).toEqual(['v1'])
  expect(store.keepVersion).toHaveBeenCalledOnce()
})

it('waits for the build when a turn ends, and keeps no broken film', async () => {
  const { cuts, film, store, edit } = setup()
  film.change({ building: true })
  const kept = cuts.keep({ session: 'session' })
  await vi.advanceTimersByTimeAsync(1_000)
  expect(store.keepVersion).not.toHaveBeenCalled()
  edit(build('two'))
  film.change({ building: false })
  await vi.advanceTimersByTimeAsync(100)
  await kept
  expect(store.keepVersion).toHaveBeenCalledWith(build('two'), [])

  film.change({ problem: { kind: 'build', text: 'Broken', at: null } })
  const broken = cuts.keep({ session: 'session' })
  await vi.advanceTimersByTimeAsync(1_000)
  await broken
  expect(store.keepVersion).toHaveBeenCalledOnce()
})

it('adds a sound that the film asks for after its version was kept', async () => {
  const { cuts, film, store, used } = setup()
  await cuts.drawn(film.built!)
  used.set('one', ['public/late.wav'])
  cuts.used('one')
  cuts.used('other')
  await vi.advanceTimersByTimeAsync(500)
  expect(store.keepVersion).toHaveBeenLastCalledWith(build('one'), ['public/late.wav'])
})

it('shows only the version that was asked for last', async () => {
  const { cuts, film, state } = setup()
  await Promise.all([cuts.show({ session: 'session', version: 'v1' }), cuts.show({ session: 'session', version: 'v2' })])
  expect(film.showParts).toHaveBeenCalledOnce()
  expect(state().showing).toBe('v2')
  await cuts.show({ session: 'session', version: null })
  expect(film.showParts).toHaveBeenLastCalledWith(null)
  expect(state().showing).toBeNull()
})

it('restores nothing while restoring is off', async () => {
  const { cuts, film, store, state } = setup()
  await cuts.drawn(film.built!)
  expect(state().versions[0]!.can).toBe('play')
  expect((await cuts.restore({ session: 'session', version: 'v1', seen: [] })).done).toBe(false)
  expect((await cuts.undo({ session: 'session' })).done).toBe(false)
  expect(store.restore).not.toHaveBeenCalled()
  expect(store.undoRestore).not.toHaveBeenCalled()
})

it('goes back to the live film after a restore, and tells which files a stopped one left alone', async () => {
  const { film, state, store } = setup(true)
  store.recover.mockResolvedValueOnce(['src/Film.tsx'])
  const cuts = cutsOf(film, store, true)
  await cuts.show({ session: 'session', version: 'v1' })
  expect((await cuts.restore({ session: 'session', version: 'v1', seen: [] })).done).toBe(true)
  expect(state().showing).toBeNull()
  expect(state().notice).toContain('src/Film.tsx')
})

it('binds Undo to the live composition in this window', async () => {
  const { cuts, store, edit } = setup(true)
  edit(build('new', 'Second'))
  await cuts.undo({ session: 'session' })
  expect(store.undoRestore).toHaveBeenCalledWith('Second')
  edit(null)
  expect((await cuts.undo({ session: 'session' })).done).toBe(false)
  expect(store.undoRestore).toHaveBeenCalledOnce()
})

it('still lists and plays past versions if the current files cannot be saved after recovery', async () => {
  const { cuts, store, film, state } = setup()
  store.keepVersion.mockRejectedValueOnce(new Error('Build changed on disk'))
  await cuts.drawn(film.built!)
  expect(state().versions).toMatchObject([{ id: 'v1', can: 'play' }])
  await cuts.show({ session: 'session', version: 'v1' })
  expect(state().showing).toBe('v1')
})

it('serves only kept bytes when live assets, aliases and unrelated cache modules exist', async () => {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'old film ')))
  try {
    const { cuts, film, store } = setup()
    film.folder = folder
    film.cache = join(folder, 'cache')
    mkdirSync(film.cache)
    mkdirSync(join(folder, 'media'))
    const secret = join(folder, 'private.txt')
    writeFileSync(secret, 'outside the asset folder')
    writeFileSync(join(folder, 'media/live.png'), 'live image')
    symlinkSync(secret, join(folder, 'media/link.txt'), 'file')
    symlinkSync(folder, join(folder, 'media/alias'), 'junction')
    const extra = 'abcdef0123456789.js'
    writeFileSync(join(film.cache, extra), 'unrelated module')
    const kept = join(folder, 'saved')
    writeFileSync(kept, 'historical bytes')
    const built = { ...build('old'), assets: 'media', film: 'abcdef0123456780.js' }
    store.showVersion.mockResolvedValueOnce({
      built, parts: new Map([[built.film, kept]]), files: new Map([['media/kept.png', kept]]),
    })
    film.change({ versions: [{ ...version('v1'), at: Date.now() + 60_000 }] })
    await cuts.show({ session: 'session', version: 'v1' })
    const origin = 'film://history'
    const source = { origin, built, folder, cache: film.cache, script: '', kept: film.showParts.mock.calls[0]![1]! }
    const request = (path: string) => answer(source, new Request(origin + '/' + path), film.signal)
    for (const path of ['link.txt', 'alias/private.txt', 'live.png', 'parts/' + extra]) {
      expect.soft((await request(path)).status, path).toBe(404)
    }
    expect(await (await request('kept.png')).text()).toBe('historical bytes')
    expect(await (await request('parts/' + built.film)).text()).toBe('historical bytes')
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
})
