import { EventEmitter } from 'node:events'
import { mkdir, mkdtemp, readdir, readFile, realpath, rm, utimes, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import type { IpcMainInvokeEvent } from 'electron'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Allow } from './allow'
import type { Film } from './film'
import type { Tool } from './parts'
import type { Build } from './worker'

let home: string
const placeOf = vi.fn(async () => ({ folder: join(home, 'project'), trusted: true }))
const projects = vi.fn(async () => [{ path: '', name: 'Test' }])
const wants = vi.fn()
const leave = vi.fn()
const send = vi.fn()
const app = Object.assign(new EventEmitter(), { quit: vi.fn() })
const cancel = vi.fn()
const take = vi.fn(async (_owner: object): Promise<Buffer | null> => null)
const joinProject = vi.fn((_files: unknown, hear: Build) => {
  hear({ kind: 'building' })
  return { worker: { choose: vi.fn(), check: async () => true }, looker: { take, cancel }, leave }
})
const runTool = vi.fn(async (_film: Film, _tool: Tool, _signal: AbortSignal): Promise<unknown> => ({ text: 'OK' }))

vi.mock('electron', () => ({
  app, BrowserWindow: { fromWebContents: (sender: { win: unknown }) => sender.win },
}))
vi.mock('../news', () => ({ person: () => null, onNews: vi.fn() }))
vi.mock('../quit', () => ({ quitting: () => true }))
vi.mock('../windows', () => ({ send, sendAll: wants }))
vi.mock('../security', () => ({ surfaceFor: (sender: { surface: string }) => sender.surface }))
vi.mock('./place', () => ({ placeOf }))
vi.mock('./project', () => ({
  joinProject, filmHome: () => home, filesFor: async (folder: string) => ({ folder, cache: home, preload: '', script: '' }),
}))
vi.mock('../../host/code/programs', () => ({ personPath: async () => dirname(process.execPath) }))
vi.mock('./parts', async () => ({ parts: { exports: (await import('./work')).work.exports, findProjects: projects, runTool } }))

const { filmHandlers: call, endFilms, runFilmTool, endFilmTool, revokeFilm, startFilms } = await import('./index')
const session = 's'
const tool: Tool = { kind: 'tool', feature: 'video', id: 'request', session, tool: 'video_open', args: {} }
const watch = { session, on: true }
const yes = { session, project: '' }
function windowOf(surface = 'app') {
  const win = Object.assign(new EventEmitter(), { webContents: new EventEmitter() })
  return { win, event: { sender: { win, surface } } as unknown as IpcMainInvokeEvent }
}

async function film(folder: string) {
  await mkdir(folder, { recursive: true })
  await writeFile(join(folder, 'package.json'), '{"dependencies":{"remotion":"4"}}')
}

beforeEach(async () => {
  vi.clearAllMocks()
  projects.mockResolvedValue([{ path: '', name: 'Test' }])
  home = await realpath(await mkdtemp(join(tmpdir(), 'stage ')))
  await mkdir(join(home, 'project'))
})
afterEach(async () => {
  app.removeAllListeners()
  vi.useRealTimers()
  endFilms()
  await rm(home, { recursive: true, force: true })
})

it('allows only the watching app window to give the human grant', async () => {
  const { event } = windowOf()
  expect(await call['app.film.watch'](watch, windowOf('browser').event)).toBeNull()
  expect(await call['app.film.watch']({ session: 'project:any', on: true }, event)).toBeNull()
  expect(placeOf).not.toHaveBeenCalled()
  expect(await call['app.film.watch'](watch, event)).toMatchObject({ none: { why: 'ask' } })
  await call['app.film.allow'](yes, windowOf().event)
  await call['app.film.allow']({ ...yes, project: '..' }, event)
  expect(await runFilmTool(tool)).toEqual({ error: expect.stringContaining('person') })
  expect(runTool).not.toHaveBeenCalled()
  expect(joinProject).not.toHaveBeenCalled()
  await call['app.film.allow'](yes, event)
  expect(joinProject).toHaveBeenCalledOnce()
  expect(await runFilmTool(tool)).toEqual({ text: 'OK' })
})

it('brings up the question when an agent opens a project that nobody allowed', async () => {
  for (const name of ['A', 'B']) await film(join(home, 'project', name))
  projects.mockResolvedValue([{ path: 'A', name: 'A' }, { path: 'B', name: 'B' }])
  expect(await runFilmTool({ ...tool, args: { path: 'B' } })).toEqual({ error: expect.stringContaining("Play this project's films") })
  expect(wants).toHaveBeenCalledExactlyOnceWith('app.film.wants', { session })
  await runFilmTool({ ...tool, args: { path: 'B', composition: 'Intro' } })
  const { event } = windowOf()
  // The pane that opens asks about the project the agent named.
  expect(await call['app.film.watch'](watch, event)).toMatchObject({ project: 'B', none: { why: 'ask' } })
  expect(joinProject).not.toHaveBeenCalled()
  // Once allowed, it opens the film the agent asked for.
  await call['app.film.allow']({ session, project: 'B' }, event)
  expect(joinProject.mock.results[0]!.value.worker.choose).toHaveBeenCalledWith('Intro', expect.anything())
})

it('stops pushes on main frame navigation and releases the last watcher on close', async () => {
  const a = windowOf()
  const b = windowOf()
  await call['app.film.watch'](watch, a.event)
  await call['app.film.watch'](watch, b.event)
  a.win.webContents.emit('did-start-navigation', { isMainFrame: true, isSameDocument: false })
  send.mockClear()
  await call['app.film.allow'](yes, b.event)
  expect(send).toHaveBeenCalled()
  expect(send.mock.calls.every(([win]) => win === b.win)).toBe(true)
  expect(leave).not.toHaveBeenCalled()
  b.win.emit('closed')
  expect(leave).toHaveBeenCalledOnce()
})

it('cancels the tool and discards a late answer', async () => {
  const { event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  runTool.mockImplementationOnce(async (_film, _tool, signal) => {
    endFilmTool(tool.id)
    expect(signal.aborted).toBe(true)
    return { text: 'Late' }
  })
  expect(await runFilmTool(tool)).toEqual({ error: 'Cancelled.' })
})

it('checks trust again before a tool and stops the worker on revocation', async () => {
  const { event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  placeOf.mockResolvedValueOnce({ folder: join(home, 'project'), trusted: false })
  expect(await runFilmTool(tool)).toHaveProperty('error')
  expect(leave).toHaveBeenCalledOnce()
  expect(runTool).not.toHaveBeenCalled()
})

it('revokes the session immediately, including a running tool and the project behind it', async () => {
  const { event, win } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  runTool.mockImplementationOnce(async (film, _tool, signal) => {
    revokeFilm(session)
    expect(signal.aborted).toBe(true)
    expect(film.signal.aborted).toBe(true)
    expect(leave).toHaveBeenCalledOnce()
    expect(send).toHaveBeenLastCalledWith(win, 'app.film.changed', expect.objectContaining({ session, none: { why: 'untrusted' } }))
    return { text: 'Late' }
  })
  expect(await runFilmTool(tool)).toEqual({ error: 'Cancelled.' })
})

it.each(['running', 'exited'])('holds an agreed quit until cleanup when the CLI has %s', async (leader) => {
  const folder = join(home, 'project')
  const cli = join(folder, 'node_modules', '@remotion', 'cli')
  await mkdir(cli, { recursive: true })
  await writeFile(join(cli, 'package.json'), JSON.stringify({ bin: 'render.cjs' }))
  await writeFile(join(cli, 'render.cjs'), `
    const fs = require('node:fs')
    fs.writeFileSync(process.argv.at(-2), 'partial')
    if (${leader === 'exited'}) {
      fs.writeFileSync('leader', String(process.pid))
      const code = "require('node:fs').writeFileSync('started', String(process.pid)); setTimeout(() => {}, 5000)"
      require('node:child_process').spawn(process.execPath, ['-e', code], { stdio: 'inherit', detached: process.platform === 'win32' }).unref()
    } else {
      fs.writeFileSync('started', String(process.pid))
      setInterval(() => {}, 30000)
    }
  `)
  startFilms()
  const { event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  joinProject.mock.calls[0]![1]({ kind: 'built', built: {
    composition: { id: 'Intro', width: 640, height: 360, fps: 30, duration: 100 }, revision: 'abcd1234',
    film: 'film.js', vendor: 'vendor.js', css: null, assets: 'public', inputs: [], scenes: null, sounds: null,
  } })
  await call['app.film.export']({ session }, event)
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  const pid = Number(await readFile(join(folder, 'started'), 'utf8'))
  if (leader === 'exited') {
    const parent = Number(await readFile(join(folder, 'leader'), 'utf8'))
    await vi.waitFor(() => expect(() => process.kill(parent, 0)).toThrow())
  }
  expect(process.kill(pid, 0)).toBe(true)
  const preventDefault = vi.fn()
  app.emit('before-quit', { preventDefault })
  expect(preventDefault).toHaveBeenCalledOnce()
  await vi.waitFor(() => expect(app.quit).toHaveBeenCalledOnce())
  await vi.waitFor(() => expect(() => process.kill(pid, 0)).toThrow())
  expect((await readdir(folder)).filter((name) => name.startsWith('.nexus-export-'))).toEqual([])
  app.emit('before-quit', { preventDefault })
  expect(preventDefault).toHaveBeenCalledOnce()
})

it('sweeps old private note pictures once, after startup', async () => {
  const dir = join(home, 'notes', 'a'.repeat(64))
  const old = join(dir, 'b'.repeat(64))
  const keep = 'c'.repeat(64)
  await mkdir(dir, { recursive: true })
  await writeFile(old, 'old')
  await utimes(old, 1, 1)
  await writeFile(join(dir, keep), 'new')
  vi.useFakeTimers()
  startFilms()
  await vi.advanceTimersByTimeAsync(1000)
  expect(await readdir(dir)).toContain('b'.repeat(64))
  await vi.advanceTimersByTimeAsync(60_000)
  await vi.waitFor(async () => expect(await readdir(dir)).toEqual([keep]))
  await writeFile(old, 'old')
  await utimes(old, 1, 1)
  await vi.advanceTimersByTimeAsync(60_000)
  expect(await readdir(dir)).toContain('b'.repeat(64))
})

async function twoProjects() {
  const root = join(home, 'project')
  for (const name of ['A', 'B']) await film(join(root, name))
  projects.mockResolvedValue(['A', 'B'].map((path) => ({ path, name: path })))
  const { event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow']({ session, project: 'A' }, event)
  await runFilmTool(tool)
  const original: Film = runTool.mock.calls[0]![0]
  wants.mockClear()
  send.mockClear()
  runTool.mockClear()
  return { original, event, allowB: () => new Allow(join(home, 'allow')).give(join(root, 'B')) }
}

it('keeps the film and its export, and asks nothing, while an export runs', async () => {
  const { original, allowB } = await twoProjects()
  original.change({ exporting: { id: 'active', state: 'working', part: 0, file: '', text: null } })
  const open = { ...tool, args: { path: 'B' } }
  for (const allowed of [false, true]) {
    if (allowed) await allowB()
    expect(await runFilmTool(open)).toMatchObject({ error: expect.stringMatching(/export/i) })
  }
  expect(original.signal.aborted).toBe(false)
  expect(original.state.project).toBe('A')
  expect(original.state.exporting?.id).toBe('active')
  expect(joinProject).toHaveBeenCalledOnce()
  expect(wants).not.toHaveBeenCalled()
})

it('asks about a new project over the film that is open, and one yes opens what the agent asked for', async () => {
  const { original, event } = await twoProjects()
  expect(await runFilmTool({ ...tool, args: { path: join(home, 'project', 'B'), composition: 'Intro' } })).toEqual({ error: expect.stringContaining("Play this project's films") })
  expect(wants).toHaveBeenCalledExactlyOnceWith('app.film.wants', { session })
  expect(send.mock.calls.at(-1)?.[2]).toMatchObject({ project: 'A', none: null, asking: { project: 'B', composition: 'Intro' } })
  expect(original.signal.aborted).toBe(false)
  // Only the window that sees the question can answer it, and only for this project.
  await call['app.film.allow']({ session, project: 'B' }, windowOf().event)
  await call['app.film.allow']({ session, project: 'A' }, event)
  expect(joinProject).toHaveBeenCalledOnce()
  await call['app.film.allow']({ session, project: 'B' }, event)
  expect(original.signal.aborted).toBe(true)
  expect(joinProject.mock.results.at(-1)!.value.worker.choose).toHaveBeenCalledWith('Intro', expect.anything())
  expect(send.mock.calls.at(-1)?.[2]).toMatchObject({ project: 'B', none: null, asking: null })
})

it('goes back to the open film without a yes, and an export stops the switch', async () => {
  const { original, event } = await twoProjects()
  await runFilmTool({ ...tool, args: { path: 'B' } })
  original.change({ exporting: { id: 'active', state: 'working', part: 0, file: '', text: null } })
  await expect(call['app.film.allow']({ session, project: 'B' }, event)).rejects.toThrow(/export/)
  await call['app.film.choose']({ session }, event)
  expect(send.mock.calls.at(-1)?.[2]).toMatchObject({ project: 'A', asking: null })
  await call['app.film.allow']({ session, project: 'B' }, event)
  expect(original.signal.aborted).toBe(false)
  expect(joinProject).toHaveBeenCalledOnce()
})

it('asks in the same way when the person picks a project that nobody allowed', async () => {
  const { original, event, allowB } = await twoProjects()
  await call['app.film.choose']({ session, project: 'B', composition: 'Intro' }, event)
  expect(send.mock.calls.at(-1)?.[2]).toMatchObject({ project: 'A', asking: { project: 'B', composition: 'Intro' } })
  expect(original.signal.aborted).toBe(false)
  await allowB()
  await call['app.film.choose']({ session, project: 'B' }, event)
  expect(original.signal.aborted).toBe(true)
  expect(send.mock.calls.at(-1)?.[2]).toMatchObject({ project: 'B', asking: null })
})

it('lists new projects when the picker opens, and remembers the films of one that was open', async () => {
  const { event, allowB } = await twoProjects()
  joinProject.mock.calls[0]![1]({ kind: 'compositions', list: [{ id: 'Intro', width: 640, height: 360, fps: 30, duration: 100 }] })
  await allowB()
  await film(join(home, 'project', 'C'))
  projects.mockResolvedValue(['A', 'B', 'C'].map((path) => ({ path, name: path })))
  await call['app.film.look']({ session }, event)
  expect(send.mock.calls.at(-1)?.[2].projects).toEqual([{ path: 'A', name: 'A', films: ['Intro'] }, { path: 'B', name: 'B' }, { path: 'C', name: 'C' }])
  await call['app.film.choose']({ session, project: 'B' }, event)
  expect(send.mock.calls.at(-1)?.[2].projects[0]).toMatchObject({ path: 'A', films: ['Intro'] })
})

it('says what is wrong with a path and leaves the open film alone', async () => {
  const { original } = await twoProjects()
  const ask = async (path: string) => (await runFilmTool({ ...tool, args: { path } }) as { error: string }).error
  expect(await ask('../other')).toContain("outside this session's folder")
  expect(await ask('/tmp/film')).toContain("outside this session's folder")
  expect(await ask('nothing')).toContain('There is no folder')
  expect(await ask('.nexus/film')).toContain('Video skips')
  expect(original.signal.aborted).toBe(false)
  expect(send).not.toHaveBeenCalled()
  expect(wants).not.toHaveBeenCalled()
})

it('validates an agent open before running the target and commits only an accepted selection', async () => {
  const { original, allowB } = await twoProjects()
  await allowB()
  for (const args of [{ path: 'B', allow: true }, { path: 'B', composition: 5 }, { path: 'B', composition: '../bad' }])
    expect(await runFilmTool({ ...tool, args })).toHaveProperty('error')
  expect(joinProject).toHaveBeenCalledOnce()
  runTool.mockResolvedValueOnce({ error: 'Unknown composition.' })
  expect(await runFilmTool({ ...tool, args: { path: 'B', composition: 'Missing' } })).toHaveProperty('error')
  expect(original.signal.aborted).toBe(false)
  expect(send).not.toHaveBeenCalled()
  expect(wants).not.toHaveBeenCalled()
  expect(await runFilmTool({ ...tool, args: { path: 'B' } })).toEqual({ text: 'OK' })
  expect(original.signal.aborted).toBe(true)
  expect(send.mock.calls.at(-1)?.[2].project).toBe('B')
  expect(wants).toHaveBeenCalledOnce()
})

it('releases the session when its last window closes after hiding Video', async () => {
  const { win, event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  await call['app.film.watch']({ session, on: false }, event)
  expect(leave).not.toHaveBeenCalled()
  win.emit('closed')
  expect(leave).toHaveBeenCalledOnce()
})

it('reports an export click that lost access before the request arrived', async () => {
  const { event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  placeOf.mockResolvedValueOnce({ folder: join(home, 'project'), trusted: false })
  await expect(call['app.film.export']({ session }, event)).rejects.toThrow(/open/i)
})

it('leaves the current film in place when a staged selection is cancelled', async () => {
  const { original, allowB } = await twoProjects()
  await allowB()
  runTool.mockImplementationOnce(async (candidate) => {
    endFilmTool(tool.id)
    expect(candidate.signal.aborted).toBe(true)
    return { text: 'Late' }
  })
  expect(await runFilmTool({ ...tool, args: { path: 'B' } })).toHaveProperty('error')
  expect(original.signal.aborted).toBe(false)
  expect(wants).not.toHaveBeenCalled()
  expect(leave).toHaveBeenCalledOnce()
})

it('cancels only the withdrawn sheet in the shared capture queue', async () => {
  const { event } = windowOf()
  await call['app.film.watch'](watch, event)
  await call['app.film.allow'](yes, event)
  joinProject.mock.calls[0]![1]({ kind: 'built', built: {
    composition: { id: 'Intro', width: 640, height: 360, fps: 30, duration: 100 }, revision: 'abcd1234',
    film: 'film.js', vendor: 'vendor.js', css: null, assets: 'public', inputs: [], scenes: null, sounds: null,
  } })
  const release: (() => void)[] = []
  const capture = () => new Promise<null>((done) => release.push(() => done(null)))
  take.mockImplementationOnce(capture).mockImplementationOnce(capture)
  const sheet = async (film: Film) => film.sheet('abcd1234', [1], 320)
  runTool.mockImplementationOnce(sheet).mockImplementationOnce(sheet)
  const first = runFilmTool({ ...tool, tool: 'video_frames' })
  await vi.waitFor(() => expect(take).toHaveBeenCalledOnce())
  const second = runFilmTool({ ...tool, tool: 'video_frames', id: 'second' })
  await vi.waitFor(() => expect(take).toHaveBeenCalledTimes(2))
  try {
    endFilmTool(tool.id)
    expect(cancel).toHaveBeenCalledExactlyOnceWith(take.mock.calls[0]![0])
    expect(take.mock.calls[0]![0]).not.toBe(take.mock.calls[1]![0])
  } finally {
    for (const done of release) done()
    await Promise.all([first, second])
  }
})

it('does not commit a pending switch if the person starts exporting in the meantime', async () => {
  const { original, allowB } = await twoProjects()
  await allowB()
  runTool.mockImplementationOnce(async () => {
    original.change({ exporting: { id: 'active', state: 'working', part: 0, file: '', text: null } })
    return { text: 'Ready' }
  })
  expect(await runFilmTool({ ...tool, args: { path: 'B' } })).toMatchObject({ error: expect.stringMatching(/export/) })
  expect(original.signal.aborted).toBe(false)
  expect(wants).not.toHaveBeenCalled()
})
