import { createHash } from 'node:crypto'
import { mkdir, mkdtemp, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Request as WorkerRequest } from '../../film/worker/worker'
import type { FilmBuilt } from '@shared/film/messages'
import type { FilmPlace } from '@shared/ipc'
import { filmTool } from './tools'
import { answer } from './scheme'
import { Allow } from './allow'
import { Session, type Services } from './session'
import { Worker, type Build } from './worker'

let root: string
let video: Session
const built: FilmBuilt = {
  revision: 'aaaa1111', assets: 'public', inputs: [], scenes: null, sounds: null,
  composition: { id: 'Film', duration: 120, fps: 30, width: 320, height: 180 },
  css: null, film: '0123456789abcdef.js', vendor: 'fedcba9876543210.js',
}
const issue = { kind: 'build' as const, at: null, text: 'Invalid source.' }

beforeEach(async () => {
  root = await realpath(await mkdtemp(join(tmpdir(), 'video ')))
  await mkdir(join(root, 'project'))
  vi.useFakeTimers()
})
afterEach(async () => {
  video.close()
  expect(vi.getTimerCount()).toBe(0)
  vi.useRealTimers()
  await rm(root, { force: true, recursive: true })
})

function setup(shared?: Worker) {
  const place = vi.fn(async (): Promise<FilmPlace | null> => ({ folder: root, trusted: true }))
  const findProjects = vi.fn(async () => [{ name: 'Test', path: 'project' }, { name: 'Root', path: '' }])
  const allow = new Allow(join(root, 'grants'))
  const stage = { warm: vi.fn(), cancelWarm: vi.fn(), sleep: vi.fn(), show: vi.fn(), reset: vi.fn(), close: vi.fn() }
  const startExport = vi.fn()
  const worker = { choose: vi.fn(), reload: vi.fn(), check: vi.fn(async () => true) }
  const take = vi.fn(async () => Buffer.from('picture'))
  const leave = vi.fn()
  let tell: Build = () => {}
  const start = vi.fn<Services['join']>((_files, hear) => {
    tell = hear
    if (shared) {
      shared.watch(hear)
      return { leave: () => shared.leave(hear), worker: shared, looker: { take } }
    }
    return { leave, worker, looker: { take } }
  })
  const files = vi.fn(async (folder: string) => ({ folder, cache: folder, preload: '', script: '' }))
  const make = (session: string) => new Session(session, null, {
    place, findProjects, allow, stage, files, parts: { findProjects, exports: () => ({ start: startExport, cancel: vi.fn() }) }, changed: vi.fn(), join: start,
  })
  video = make('session')
  return { make, startExport, place, findProjects, allow, stage, worker, take, leave, start, files, hear: (message: Parameters<Build>[0]) => tell(message) }
}

it('does not discover in the cloud or without trust, or start before a human grant', async () => {
  const { place, findProjects, start, files } = setup()
  place.mockResolvedValueOnce(null).mockResolvedValueOnce({ folder: root, trusted: false })
  await video.open()
  expect(video.state.none?.why).toBe('cloud')
  await video.open()
  expect(video.state.none?.why).toBe('untrusted')
  expect(findProjects).not.toHaveBeenCalled()
  await video.open()
  expect(video.state.none?.why).toBe('ask')
  expect(files).not.toHaveBeenCalled()
  await video.open('', undefined, true)
  expect(video.state.none?.why).toBe('ask')
  expect(start).not.toHaveBeenCalled()
  await video.open('', undefined, true)
  expect(start).toHaveBeenCalledOnce()
  expect(await new Allow(join(root, 'grants')).has(root)).toBe(true)
  await video.open('project')
  expect(video.state.none?.why).toBe('ask')
})

it('refuses links and undiscovered projects, including on approval', async () => {
  const { start } = setup()
  await video.open()
  await rm(join(root, 'project'), { recursive: true })
  await symlink(root, join(root, 'project'), 'junction')
  await video.open('project', undefined, true)
  expect(video.state.none?.why).toBe('no-project')
  await video.open('other')
  expect(video.state.none?.why).toBe('no-project')
  expect(start).not.toHaveBeenCalled()
})

it('keeps the last good revision on failure and recovers with a later build', async () => {
  const { allow, stage, hear, worker } = setup()
  await allow.give(root)
  video.visible(true)
  await video.open('')
  hear({ kind: 'built', built })
  video.drawn(built)
  hear({ kind: 'building' })
  hear({ kind: 'problem', problem: issue })
  expect(video.state).toMatchObject({ building: false, problem: issue, revision: built.revision })
  hear({ kind: 'none', why: 'missing', needs: ['react'] })
  expect(video.state.none).toBeNull()
  expect(stage.show).toHaveBeenCalledOnce()
  const next = { ...built, revision: 'aaaa2222' }
  hear({ kind: 'built', built: next })
  video.say({ kind: 'problem', revision: next.revision, problem: { ...issue, kind: 'run' } })
  expect(video.state.revision).toBe(built.revision)
  hear({ kind: 'built', built: next })
  expect(video.state).toMatchObject({ problem: null, revision: next.revision })
  video.choose('Next')
  expect(worker.choose).toHaveBeenCalledWith('Next', expect.any(Function))
  hear({ kind: 'built', built })
  expect(video.state.revision).toBe(next.revision)
})

it('deduplicates observations by id and ignores old messages and observations over the film file', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const scene = { id: 'intro', name: 'Intro', from: 0, to: 8 }
  const seen = { kind: 'seen' as const, revision: built.revision, scenes: [scene], sounds: [] }
  video.say(seen)
  video.say({ ...seen, scenes: [{ ...scene, to: 16 }] })
  video.say({ ...seen, revision: 'bbbb1111' })
  expect(video.state.timeline?.scenes).toEqual([{ ...scene, to: 16 }])
  hear({ kind: 'built', built: { ...built, scenes: [], sounds: [] } })
  video.say(seen)
  expect(video.state.timeline).toEqual({ source: 'file', scenes: [], sounds: [] })
})

it('pins an old version during live rebuilds and never returns stale pixels', async () => {
  const { allow, hear, take } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const pending = film.picture(built.revision, 2, 320)
  const older = { ...built, revision: 'bbbb1111' }
  film.showParts(older)
  expect(await pending).toBeNull()
  hear({ kind: 'built', built: { ...built, revision: 'aaaa2222' } })
  expect(film.state.revision).toBe(older.revision)
  expect(await film.sheet(built.revision, [0, 1], 240)).toBeNull()
  expect(take).toHaveBeenCalledOnce()
  film.showParts(null)
  expect(film.state.revision).toBe('aaaa2222')
})

it('ends the view and worker after a minute hidden and rebuilds the selected film on return', async () => {
  const { allow, hear, leave, stage, worker, start } = setup()
  await allow.give(root)
  video.visible(true)
  await video.open('')
  hear({ kind: 'built', built })
  video.visible(false)
  await vi.advanceTimersByTimeAsync(59_999)
  expect(leave).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(1)
  expect(leave).toHaveBeenCalledOnce()
  expect(stage.sleep).toHaveBeenCalled()
  expect(video.state.open?.id).toBe('Film')
  await video.open()
  expect(start).toHaveBeenCalledTimes(2)
  expect(worker.choose).toHaveBeenCalledWith('Film', expect.any(Function))
})

it('ends active work when trust goes away, including pending hook work', async () => {
  const { allow, place, leave } = setup()
  await allow.give(root)
  await video.open('')
  const film = video.film!
  place.mockResolvedValue({ folder: root, trusted: false })
  await vi.advanceTimersByTimeAsync(5_000)
  expect(film.signal.aborted).toBe(true)
  expect(leave).toHaveBeenCalledOnce()
  film.change({ building: true })
  expect(video.state).toMatchObject({ none: { why: 'untrusted' }, building: false })
  expect(vi.getTimerCount()).toBe(0)
})

it('ignores an answer that arrives after an account switch', async () => {
  const { place, start, findProjects } = setup()
  let resolve!: (place: FilmPlace) => void
  place.mockReturnValueOnce(new Promise((done) => { resolve = done }))
  const opening = video.open()
  video.close()
  resolve({ folder: root, trusted: true })
  await opening
  expect(findProjects).not.toHaveBeenCalled()
  expect(start).not.toHaveBeenCalled()
})

it('binds saved files to both the stage and capture until returning to live, even for the same build', async () => {
  const { allow, hear, take, stage } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const live = stage.show.mock.calls[0]![0]
  const pending = film.picture(built.revision, 2, 160)
  const kept = (path: string) => join(root, 'kept', path)
  film.showParts(built, kept)
  expect.soft(await pending).toBeNull()
  expect.soft(stage.show).toHaveBeenLastCalledWith(expect.objectContaining({ kept }), built)
  await film.sheet(built.revision, [0, 1], 160)
  expect.soft(take).toHaveBeenLastCalledWith(expect.anything(), built, [0, 1], 160, 'sheet', undefined, expect.objectContaining({ kept }))
  film.showParts(null)
  expect(stage.show).toHaveBeenLastCalledWith(live, built)
})

it('reports only the distinct asset paths of each revision as the page requests them', async () => {
  const { allow, hear, stage } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const origin = 'film://stage'
  const request = async (path: string) => {
    const [files, shown] = stage.show.mock.calls.at(-1)!
    const response = await answer({ ...files, origin, built: shown }, new Request(origin + '/' + path), film.signal)
    await response.body?.cancel()
  }
  await mkdir(join(root, 'public'))
  await writeFile(join(root, 'public', 'a b.png'), 'bytes')
  await writeFile(join(root, 'public', 'clip.wav'), 'audio')
  await request('page.js')
  await request('parts/' + built.film)
  await request('a%20b.png?first')
  await request('a%20b.png?again')
  const initial = film.assetsUsed(built.revision)
  expect(initial).toEqual(['public/a b.png'])
  await request('clip.wav')
  expect(film.assetsUsed(built.revision)).toEqual(['public/a b.png', 'public/clip.wav'])
  expect(initial).toEqual(['public/a b.png'])
  hear({ kind: 'built', built: { ...built, revision: 'bbbb2222' } })
  await request('clip.wav')
  expect(film.assetsUsed('bbbb2222')).toEqual(['public/clip.wav'])
  expect(film.assetsUsed('unknown')).toEqual([])
})

it('a second session joins with the good film, its build problem and the current retry', async () => {
  let send!: Build
  const shared = new Worker(root, 'cache', (hear) => {
    send = hear
    return { send: vi.fn(), kill: vi.fn() }
  })
  const { allow, make } = setup(shared)
  await allow.give(root)
  const other = make('second')
  try {
    await video.open('')
    send({ kind: 'compositions', list: [built.composition] })
    send({ kind: 'built', built })
    send({ kind: 'problem', problem: issue })
    send({ kind: 'building' })
    await other.open('')
    expect(other.state).toEqual({ ...video.state, session: 'second' })
    expect(other.film?.built).toEqual(built)
    send({ kind: 'built', built: { ...built, revision: 'bbbb2222' } })
    expect(other.state).toMatchObject({ problem: null, building: false, revision: 'bbbb2222' })
  } finally {
    other.close()
  }
})

function pair() {
  const builds: string[] = []
  let selected = ''
  let tell!: Build
  const fork = vi.fn((send: (message: unknown) => void) => {
    tell = send
    return {
      send(message: WorkerRequest) {
        if (message.kind === 'check') return send({ kind: 'checked', id: message.id, generation: 1 })
        if (message.kind !== 'choose' || message.composition === selected) return
        selected = message.composition
        start()
      },
      kill: vi.fn(),
    }
  })
  function start() {
    builds.push(selected)
    tell({ kind: 'building' })
  }
  function finish(revision: string, hash = revision) {
    const composition = { ...built.composition, id: selected }
    const inputs = [selected + '.tsx', 'shared.ts'].map((path) => ({ path, hash }))
    tell({ kind: 'built', built: { ...built, composition, revision, inputs } })
  }
  const shared = new Worker(root, 'cache', fork)
  const { make, allow } = setup(shared)
  const other = make('second')
  async function open(hash?: string) {
    await allow.give(root)
    await video.open('', 'Intro')
    finish('aaaa1111', hash)
    await other.open('', 'Outro')
    finish('bbbb1111', hash)
    builds.length = 0
  }
  function problem(file?: string) {
    const at = file ? { file, line: 1, column: 1, component: null } : null
    tell({ kind: 'problem', problem: { ...issue, at } })
  }
  return { open, other, builds, start, finish, fork, problem }
}

it('rebuilds the other open composition before its old revision can answer for an edit', async () => {
  const { open, other, builds, start, finish, fork } = pair()
  try {
    await open()
    start()
    finish('bbbb1111')
    expect(video.state.building).toBe(true)
    expect(await video.film!.sheet('aaaa1111', [0], 320)).toBeNull()
    expect(builds).toEqual(['Outro', 'Intro'])
    finish('aaaa2222')
    expect(video.state).toMatchObject({ revision: 'aaaa2222', building: false, problem: null })
    expect(other.state).toMatchObject({ revision: 'bbbb1111', building: false, problem: null })
    expect(fork).toHaveBeenCalledOnce()
  } finally {
    other.close()
  }
})

it.each(['closes', 'switches to Intro'])('keeps one Intro build per save after the other session %s', async (action) => {
  const { open, other, builds, start, finish, fork } = pair()
  try {
    await open()
    if (action === 'closes') other.close()
    else other.choose('Intro')
    expect(builds).toEqual(['Intro'])
    finish('aaaa1111')
    start()
    finish('aaaa3333')
    expect(builds).toEqual(['Intro', 'Intro'])
    expect(video.state).toMatchObject({ revision: 'aaaa3333', building: false })
    if (action !== 'closes') expect(other.state).toMatchObject({ revision: 'aaaa3333', building: false })
    expect(fork).toHaveBeenCalledOnce()
  } finally {
    other.close()
  }
})

it('updates both revisions for shared edits and routes a failure only to the composition being built', async () => {
  const { open, other, builds, start, finish, problem } = pair()
  try {
    await open()
    start()
    finish('bbbb2222')
    finish('aaaa2222')
    expect(builds).toEqual(['Outro', 'Intro'])
    expect(video.state.revision).toBe('aaaa2222')
    expect(other.state.revision).toBe('bbbb2222')
    start()
    problem()
    finish('bbbb2222')
    expect(video.state).toMatchObject({ problem: issue, revision: 'aaaa2222', building: false })
    expect(other.state).toMatchObject({ problem: null, revision: 'bbbb2222', building: false })
    expect(await video.film!.sheet('aaaa2222', [0], 320)).toBeNull()
    start()
    finish('bbbb3333')
    finish('aaaa3333')
    expect(video.state).toMatchObject({ revision: 'aaaa3333', problem: null })
    expect(other.state.revision).toBe('bbbb3333')
  } finally {
    other.close()
  }
})

it.each([false, true])('checks the other film when a syntax error in Intro blocks root discovery (shared edit %s)', async (changed) => {
  const { open, other, start, problem, builds } = pair()
  try {
    await open(createHash('sha256').update('original').digest('hex'))
    await writeFile(join(root, 'Intro.tsx'), 'broken')
    await writeFile(join(root, 'Outro.tsx'), 'original')
    await writeFile(join(root, 'shared.ts'), changed ? 'changed' : 'original')
    start()
    problem('Intro.tsx')
    await vi.waitFor(() => expect(builds).toEqual(['Outro', 'Intro']))
    problem('Intro.tsx')
    expect(video.state.problem?.at?.file).toBe('Intro.tsx')
    await vi.waitFor(() => expect(other.state.building).toBe(false))
    expect(other.state.problem === null).toBe(!changed)
    expect(await other.film!.sheet('bbbb1111', [0], 320)).toEqual(changed ? null : Buffer.from('picture'))
  } finally {
    other.close()
  }
})

it('explains that playback stopped and clears the error only after a matching redraw', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  video.drawn(built)
  const problem = { kind: 'run' as const, at: null, text: 'Bad frame' }
  video.say({ kind: 'problem', revision: built.revision, problem })
  expect(video.state.problem).toEqual({ ...problem, text: 'Playback stopped. Reload to try again.\nBad frame' })
  video.drawn({ ...built, revision: 'deadbeef' })
  expect(video.state.problem?.kind).toBe('run')
  video.drawn(built)
  expect(video.state.problem).toBeNull()
  hear({ kind: 'problem', problem: issue })
  video.drawn(built)
  expect(video.state.problem).toEqual(issue)
})

it('does not wait on an undecided session when the other picks the first film', async () => {
  let send!: Build
  const child = { send: vi.fn(), kill: vi.fn() }
  const shared = new Worker(root, 'cache', (hear) => {
    send = hear
    return child
  })
  const { allow, make } = setup(shared)
  await allow.give(root)
  const other = make('other')
  try {
    await video.open('')
    send({ kind: 'building' })
    send({ kind: 'compositions', list: [built.composition, { ...built.composition, id: 'Next' }] })
    await other.open('')
    video.choose('Film')
    expect(child.send).toHaveBeenLastCalledWith({ kind: 'choose', composition: 'Film' })
  } finally {
    other.close()
  }
})

it('keeps the live build pending when returning from a saved version mid-edit', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const old = { ...built, revision: 'bbbb1111' }
  film.showParts(old)
  hear({ kind: 'building' })
  film.showParts(null)
  expect(video.state.building).toBe(true)
  expect(await film.sheet(built.revision, [0], 320)).toBeNull()
  film.showParts(old)
  hear({ kind: 'problem', problem: issue })
  film.showParts(null)
  expect(video.state.problem).toEqual(issue)
})

it('never clears a failed swap by redrawing the previous revision', async () => {
  const { allow, hear, stage } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  video.drawn(built)
  const next = { ...built, revision: 'cccc2222' }
  hear({ kind: 'built', built: next })
  video.say({ kind: 'problem', revision: next.revision, problem: { kind: 'run', at: null, text: 'Broken swap' } })
  video.visible(true)
  const last = stage.show.mock.calls.at(-1)![1]
  video.drawn(last)
  expect(video.state.problem?.kind).toBe('run')
  expect(await video.film!.sheet(built.revision, [0], 320)).toBeNull()
})

it('rechecks already completed compositions on a second save during a pass', async () => {
  const { open, other, builds, start, finish } = pair()
  try {
    await open()
    start()
    finish('bbbb2222')
    const pending = other.film!.sheet('bbbb2222', [1], 320)
    start()
    expect(await pending).toBeNull()
    finish('aaaa3333')
    expect(other.state.building).toBe(true)
    finish('bbbb3333')
    expect(builds).toEqual(['Outro', 'Intro', 'Intro', 'Outro'])
    expect(other.state).toMatchObject({ revision: 'bbbb3333', building: false })
    expect(video.state).toMatchObject({ revision: 'aaaa3333', building: false })
  } finally {
    other.close()
  }
})

it('waits for a fresh result on wake and keeps a page error from ending the build', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  await vi.advanceTimersByTimeAsync(60_000)
  await video.open('')
  expect(video.state.building).toBe(true)
  expect(await video.film!.sheet(built.revision, [0], 320)).toBeNull()
  hear({ kind: 'building' })
  video.say({ kind: 'problem', revision: built.revision, problem: { ...issue, kind: 'run' } })
  video.drawn(built)
  expect(video.state.building).toBe(true)
  hear({ kind: 'built', built: { ...built, revision: 'bbbb2222' } })
  expect(video.state).toMatchObject({ revision: 'bbbb2222', building: false })
})

it('asks for a choice as soon as a multi-film list arrives and ignores a repeated live choice', async () => {
  const { allow, hear, worker } = setup()
  await allow.give(root)
  await video.open('')
  const list = [built.composition, { ...built.composition, id: 'Next' }]
  hear({ kind: 'compositions', list })
  expect(video.state).toMatchObject({ building: false, compositions: list, open: null })
  video.choose('Film')
  expect(video.state.building).toBe(true)
  hear({ kind: 'built', built })
  await video.open('', 'Film')
  expect(video.state.building).toBe(false)
  expect(worker.choose).toHaveBeenCalledOnce()
  video.film!.showParts({ ...built, revision: 'deadbeef' })
  video.choose('Film')
  expect(video.state).toMatchObject({ building: false, revision: built.revision })
  expect(worker.choose).toHaveBeenCalledOnce()
})

it('keeps building a requested composition when the list arrives', async () => {
  const { allow, hear, worker } = setup()
  await allow.give(root)
  await video.open('', 'Film')
  hear({ kind: 'compositions', list: [built.composition, { ...built.composition, id: 'Next' }] })
  expect(worker.choose).toHaveBeenCalledWith('Film', expect.any(Function))
  expect(video.state.building).toBe(true)
})

it('reports a failed live build to tools after Back to current, including another edit during history', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const tools = {
    state: () => video.state, folder: root, open: vi.fn(), sheet: vi.fn(), startExport: vi.fn(), exportStatus: vi.fn(),
  }
  for (const pending of [true, false]) {
    film.showParts({ ...built, revision: 'bbbb1111' })
    film.change({ showing: 'older' })
    hear({ kind: 'building' })
    if (!pending) hear({ kind: 'problem', problem: issue })
    film.showParts(null)
    film.change({ showing: null })
    expect(video.state.building).toBe(pending)
    expect(await filmTool(tools, 'video_frames', { frames: [0] })).toHaveProperty('error')
    expect(await filmTool(tools, 'video_export', {})).toHaveProperty('error')
    if (!pending) expect(await filmTool(tools, 'video_open', {})).toHaveProperty('error')
  }
  expect(tools.startExport).not.toHaveBeenCalled()
  expect(tools.sheet).not.toHaveBeenCalled()
})

it('checks for a save before a tool read and again after capture, without waiting for a watch tick', async () => {
  let send!: (message: unknown) => void
  const requests: number[] = []
  const shared = new Worker(root, 'cache', (hear) => {
    send = hear
    return {
      send(message) {
        if (message.kind === 'check') requests.push(message.id)
      },
      kill: vi.fn(),
    }
  })
  const { allow } = setup(shared)
  await allow.give(root)
  await video.open('')
  send({ kind: 'built', built })
  const settled = video.settled()
  expect(requests).toHaveLength(1)
  send({ kind: 'building' })
  const next = { ...built, revision: 'aaaa2222' }
  send({ kind: 'built', built: next })
  send({ kind: 'checked', id: requests[0], generation: 2 })
  expect(await settled).toBe(true)
  expect(video.state.revision).toBe(next.revision)
  const picture = video.film!.sheet(next.revision, [1], 320)
  await vi.advanceTimersByTimeAsync(0)
  expect(requests).toHaveLength(2)
  send({ kind: 'building' })
  send({ kind: 'built', built: { ...built, revision: 'aaaa3333' } })
  send({ kind: 'checked', id: requests[1], generation: 3 })
  expect(await picture).toBeNull()
  const last = video.settled()
  video.close()
  expect(await last).toBe(false)
})

it('drains a dependency change discovered by the stamp check before acknowledging its generation', async () => {
  setup()
  let checks = 0
  const compile = vi.fn(async () => ({ list: [built.composition], built: { ...built, revision: checks ? 'aaaa2222' : built.revision } }))
  vi.doMock('../../film/worker/watch', () => ({ watching: (_: string, change: (file: string) => void) => ({
    check() { if (!checks++) change('src/dependency.ts') }, close() {}, update() {},
  }) }))
  vi.doMock('../../film/worker/build', () => ({ builder: () => ({
    list: async () => [built.composition], compile, files: () => [], assetFiles: () => [], focus: () => [], assets: 'public', close() {},
  }) }))
  try {
    const { worker } = await import('../../film/worker/worker')
    const replies: unknown[] = []
    const receive = worker((m) => replies.push(m), vi.fn())
    receive({ kind: 'open', folder: root, cache: join(root, 'cache') })
    await vi.advanceTimersByTimeAsync(0)
    receive({ kind: 'check', id: 7 })
    await vi.advanceTimersByTimeAsync(0)
    expect(replies.slice(-2)).toMatchObject([
      { kind: 'built', built: { revision: 'aaaa2222' } }, { kind: 'checked', id: 7, generation: expect.any(Number) },
    ])
    receive({ kind: 'close' })
  } finally {
    vi.doUnmock('../../film/worker/build')
    vi.doUnmock('../../film/worker/watch')
  }
})

it('starts the empty page only after a grant, alongside the builder, and cancels it on failure', async () => {
  const { stage, start, hear } = setup()
  await video.open('')
  expect(stage.warm).not.toHaveBeenCalled()
  await video.open('', undefined, true)
  expect(stage.warm).toHaveBeenCalledOnce()
  expect(stage.warm.mock.invocationCallOrder[0]).toBeLessThan(start.mock.invocationCallOrder[0]!)
  expect(stage.show).not.toHaveBeenCalled()
  hear({ kind: 'problem', problem: issue })
  expect(stage.cancelWarm).toHaveBeenCalledOnce()
})

it('does not renew or restart a hidden builder for a disk permission check', async () => {
  const { allow, start, leave, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  await vi.advanceTimersByTimeAsync(59_000)
  expect(await video.authorized()).toBe(true)
  await vi.advanceTimersByTimeAsync(1000)
  expect(leave).toHaveBeenCalledOnce()
  expect(await video.authorized()).toBe(true)
  expect(start).toHaveBeenCalledOnce()
  expect(video.film!.built).toBeNull()
  expect(video.state).toMatchObject({ open: built.composition, timeline: null, versions: [], compositions: [] })
  await video.settled()
  expect(start).toHaveBeenCalledTimes(2)
})

it('retains assets through the outgoing draw and drops them after replacement or sleep', async () => {
  const { allow, hear, stage } = setup()
  await allow.give(root)
  await video.open('')
  const film = video.film!
  hear({ kind: 'built', built })
  video.drawn(built)
  const source = stage.show.mock.calls[0]![0]
  source.used!(built.revision, 'public/a.png')
  const next = { ...built, revision: 'bbbb2222' }
  hear({ kind: 'built', built: next })
  expect(film.assetsUsed(built.revision)).toEqual(['public/a.png'])
  video.drawn(next)
  source.used!(built.revision, 'public/late.png')
  source.used!(next.revision, 'public/b.png')
  expect(film.assetsUsed(built.revision)).toEqual([])
  expect(film.assetsUsed(next.revision)).toEqual(['public/b.png'])
  await vi.advanceTimersByTimeAsync(60_000)
  expect(film.assetsUsed(next.revision)).toEqual([])
})

it('shows the export job a live failure or rebuild after viewing history, so that it can say why it does not start', async () => {
  const { allow, hear, startExport } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const seen: unknown[] = []
  startExport.mockImplementation(() => void seen.push(film.state.problem ? 'problem' : film.state.building ? 'building' : 'ready'))
  const start = () => video.exports!.start({ session: video.session })
  film.showParts({ ...built, revision: 'aaaa2222' })
  hear({ kind: 'building' })
  film.showParts(null)
  await start()
  hear({ kind: 'problem', problem: issue })
  await start()
  hear({ kind: 'built', built })
  await start()
  expect(seen).toEqual(['building', 'problem', 'ready'])
})

it('does not accept a failed stamp read as permission to use a preview', async () => {
  let send!: (message: unknown) => void
  const shared = new Worker(root, 'cache', (hear) => {
    send = hear
    return {
      send(message) {
        if (message.kind === 'check') send({ kind: 'checked', id: message.id, generation: 1, ok: false })
      },
      kill: vi.fn(),
    }
  })
  const { allow } = setup(shared)
  await allow.give(root)
  await video.open('')
  send({ kind: 'built', built })
  expect(await video.settled()).toBe(false)
  expect(await video.film!.sheet(built.revision, [0], 320)).toBeNull()
})

it('invalidates both films if a save reaches the child together with a change of selection', async () => {
  let send!: (message: unknown) => void
  const shared = new Worker(root, 'cache', (hear) => {
    send = hear
    return { send: vi.fn(), kill: vi.fn() }
  })
  const { allow, make } = setup(shared)
  const other = make('other')
  try {
    await allow.give(root)
    await video.open('')
    send({ kind: 'built', built })
    await other.open('', 'Next')
    send({ kind: 'building', selection: 'Next', edit: true })
    expect(video.state.building).toBe(true)
    expect(other.state.building).toBe(true)
    send({ kind: 'built', built: { ...built, composition: { ...built.composition, id: 'Next' } } })
    expect(video.state.building).toBe(true)
    send({ kind: 'building', selection: 'Film', edit: false })
    send({ kind: 'built', built: { ...built, revision: 'ffff2222' } })
    expect(video.state).toMatchObject({ revision: 'ffff2222', building: false })
    expect(other.state.building).toBe(false)
  } finally {
    other.close()
  }
})

it('does not publish sparse composition or scene lists across the session boundary', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  const list = [built.composition]
  hear({ kind: 'compositions', list })
  hear({ kind: 'compositions', list: structuredClone(new Array(2)) })
  expect(video.state.compositions).toEqual(list)
  hear({ kind: 'built', built })
  const next = { ...built, scenes: structuredClone(new Array(1)), revision: 'aaaa2222' }
  hear({ kind: 'built', built: next })
  expect(video.state.revision).toBe(built.revision)
  video.film!.showParts(next)
  expect(video.state.revision).toBe(built.revision)
})

it('releases the remaining build when a hidden export ends after idle expiry', async () => {
  const { allow, hear } = setup()
  await allow.give(root)
  await video.open('')
  hear({ kind: 'built', built })
  const film = video.film!
  const job = { id: 'job', state: 'working' as const, part: 0, file: 'movie.mp4', text: null }
  film.change({ exporting: job })
  await vi.advanceTimersByTimeAsync(60_000)
  expect(film.built).toBe(built)
  film.change({ exporting: { ...job, state: 'done' } })
  expect(film.built).toBeNull()
  expect(video.state).toMatchObject({ open: built.composition, timeline: null })
})

it('detects a repaired dependency before a delayed watcher reports it, even without a successful preview', async () => {
  setup()
  vi.resetModules()
  const file = join(root, 'Film.tsx')
  await writeFile(file, 'broken')
  const compile = vi.fn().mockRejectedValueOnce(Error('Syntax error')).mockResolvedValue({ list: [built.composition], built })
  vi.doMock('../../film/worker/build', () => ({ builder: () => ({
    list: async () => [built.composition], compile, files: () => ['Film.tsx'], assetFiles: () => [], focus: () => [], assets: 'public', close() {},
  }) }))
  vi.doMock('../../film/worker/cache', async (load) => ({
    ...await load<Record<string, unknown>>(), cached: () => compile.mock.calls.length > 1 ? { built } : undefined,
  }))
  try {
    const { worker } = await import('../../film/worker/worker')
    const replies: unknown[] = []
    const receive = worker((m) => replies.push(m), vi.fn())
    receive({ kind: 'open', folder: root, cache: join(root, 'cache') })
    await vi.advanceTimersByTimeAsync(0)
    expect(replies.at(-1)).toMatchObject({ kind: 'problem' })
    await writeFile(file, 'repaired')
    receive({ kind: 'check', id: 1 })
    await vi.advanceTimersByTimeAsync(0)
    expect(replies.slice(-2)).toMatchObject([{ kind: 'built' }, { kind: 'checked', id: 1, ok: true }])
    receive({ kind: 'close' })
  } finally {
    vi.doUnmock('../../film/worker/watch')
    vi.doUnmock('../../film/worker/build')
    vi.doUnmock('../../film/worker/cache')
    vi.resetModules()
  }
})
