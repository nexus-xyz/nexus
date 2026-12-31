import { spawnSync } from 'node:child_process'
import { randomUUID, createHash } from 'node:crypto'
import { mkdir, mkdtemp, readFile, readdir, realpath, rename, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { FilmBuilt } from '@shared/film/messages'
import type { Film } from './film'
import { empty, showing } from './state'
import { work } from './work'

vi.mock('./project', () => ({ filmHome: () => folder }))
vi.mock('../../host/code/programs', () => ({ personPath: async () => dirname(process.execPath) }))

const hash = (source: string) => createHash('sha256').update(source).digest('hex')
let folder: string
const owners: AbortController[] = []
beforeEach(async () => {
  folder = await realpath(await mkdtemp(join(tmpdir(), 'video work ')))
})
afterEach(async () => {
  for (const owner of owners.splice(0)) owner.abort()
  await vi.waitFor(async () => expect((await readdir(folder)).filter((name) => name.startsWith('.nexus-export-'))).toEqual([]))
  await rm(folder, { recursive: true, force: true })
})

function build(id = 'Intro', revision = 'aabbccdd'): FilmBuilt {
  return {
    composition: { id, width: 640, height: 360, fps: 30, duration: 100 }, revision, inputs: [],
    film: 'film.js', vendor: 'vendor.js', css: null, assets: 'public', scenes: null, sounds: null,
  }
}

function pane(session: string, built = build()) {
  const owner = new AbortController()
  owners.push(owner)
  const state = { ...empty(session), ...showing(built) }
  const film = {
    session, folder, cache: folder, scope: null, state, built, signal: owner.signal, settled: vi.fn(async () => true),
    change: (patch) => Object.assign(state, patch),
    choose() {}, showParts() {}, assetsUsed: () => [], picture: async () => null, sheet: async () => null,
  } satisfies Film
  const buttons = work.exports!(film)
  return { film, start: () => buttons.start({ session }) }
}

it('shows the second session why the project cannot start another export', async () => {
  const first = pane('first')
  const second = pane('second')
  first.start()
  second.start()
  expect(first.film.state.exporting?.state).toBe('working')
  expect(second.film.state.exporting).toMatchObject({ state: 'failed', text: expect.stringMatching(/export.*running/i) })
})

async function cli(script: string) {
  const dir = join(folder, 'node_modules', '@remotion', 'cli')
  await mkdir(dir, { recursive: true })
  await writeFile(join(dir, 'package.json'), JSON.stringify({ bin: { remotion: 'render.cjs' } }))
  await writeFile(join(dir, 'render.cjs'), `
    const fs = require('node:fs')
    const args = process.argv.slice(3)
    const [composition, output] = args.slice(-3)
    function box(name, ...parts) {
      const body = parts.length ? Buffer.concat(parts) : Buffer.alloc(4)
      const header = Buffer.alloc(8)
      header.writeUInt32BE(8 + body.length)
      header.write(name, 4)
      return Buffer.concat([header, body])
    }
    const track = box('trak', box('mdia', box('hdlr', Buffer.alloc(8), Buffer.from('vide'))))
    const save = () => fs.writeFileSync(output, Buffer.concat([box('ftyp'), box('moov', box('mvhd'), track), box('mdat', Buffer.from(composition))]))
    fs.writeFileSync('started', JSON.stringify(args))
    ${script}
  `)
}

it('finishes the original export when the pane switches compositions', async () => {
  await cli("const timer = setInterval(() => { if (fs.existsSync('finish')) { clearInterval(timer); save() } }, 10)")
  const { film, start } = pane('editor')
  start()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  film.built = build('Outro', '1234abcd')
  film.change(showing(film.built))
  await writeFile(join(folder, 'finish'), '')
  await vi.waitFor(() => expect(film.state.exporting?.state).not.toBe('working'))
  expect(film.state.exporting).toMatchObject({ state: 'done', file: 'out/Intro.mp4' })
  expect((await readFile(join(folder, 'out/Intro.mp4'))).toString()).toContain('Intro')
})

it.each(['src/film-entry.ts', 'start.ts'])('passes the registration file %s from the preview to the CLI', async (entry) => {
  await cli('save()')
  await mkdir(join(folder, 'src'))
  await writeFile(join(folder, entry), 'registerRoot(Root)')
  const { film, start } = pane('editor')
  Object.assign(film.built, { entry, inputs: [{ path: entry, hash: hash('registerRoot(Root)') }] })
  start()
  await vi.waitFor(() => expect(film.state.exporting?.state).toBe('done'))
  const args = JSON.parse(await readFile(join(folder, 'started'), 'utf8'))
  expect(args.slice(0, 2)).toEqual([join(folder, entry), 'Intro'])
})

it('stops a long render on an atomic save to its original input even after switching films', async () => {
  await cli('setInterval(() => {}, 30_000)')
  await mkdir(join(folder, 'src'))
  await writeFile(join(folder, 'src/title.ts'), 'Hello')
  const { film, start } = pane('editor')
  film.built.inputs = [{ path: 'src/title.ts', hash: hash('Hello') }]
  start()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  film.built = build('Outro', '1234abcd')
  film.change(showing(film.built))
  await writeFile(join(folder, 'saved'), 'Goodbye')
  await rename(join(folder, 'saved'), join(folder, 'src/title.ts'))
  await vi.waitFor(() => expect(film.state.exporting).toMatchObject({ state: 'failed', text: expect.stringMatching(/changed/i) }), { timeout: 2500 })
  expect(await readdir(folder)).not.toContain('out')
})

it('refuses an edit that reached disk before the preview noticed it', async () => {
  await cli('save()')
  const { film, start } = pane('editor')
  film.built.inputs = [{ path: 'title.ts', hash: hash('Before') }]
  await writeFile(join(folder, 'title.ts'), 'After')
  start()
  await vi.waitFor(() => expect(film.state.exporting?.state).not.toBe('working'))
  expect(film.state.exporting).toMatchObject({ state: 'failed', text: expect.stringMatching(/changed/i) })
  expect(await readdir(folder)).not.toContain('started')
})

it('clears an abandoned export on project open and leaves a live export and unrelated files alone', async () => {
  await cli("fs.writeFileSync(output, 'running'); setInterval(() => {}, 30_000)")
  const first = pane('first')
  first.start()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  const active = (await readdir(folder)).find((name) => name.startsWith('.nexus-export-'))!
  const dead = spawnSync(process.execPath, ['-e', '']).pid
  const stale = '.nexus-export-' + dead + '-' + randomUUID()
  const other = '.nexus-export-archive'
  for (const name of [stale, other]) {
    await mkdir(join(folder, name))
    await writeFile(join(folder, name, 'film.mp4'), 'previous')
  }
  try {
    pane('second')
    await vi.waitFor(async () => expect(await readdir(folder)).not.toContain(stale))
    expect(await readFile(join(folder, active, 'film.mp4'), 'utf8')).toBe('running')
    expect(await readFile(join(folder, other, 'film.mp4'), 'utf8')).toBe('previous')
  } finally {
    for (const name of [stale, other]) await rm(join(folder, name), { recursive: true, force: true })
  }
})

it('stops when a computed asset changes before its first frame has played', async () => {
  await cli('setInterval(() => {}, 30_000)')
  await mkdir(join(folder, 'public', 'images'), { recursive: true })
  const asset = join(folder, 'public', 'images', 'frame-003.png')
  await writeFile(asset, 'first image')
  const { film, start } = pane('editor')
  start()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  await writeFile(asset, 'new image')
  await vi.waitFor(() => expect(film.state.exporting).toMatchObject({ state: 'failed', text: expect.stringMatching(/changed/i) }), { timeout: 2500 })
})

it.each([
  { showing: 'previous' }, { building: true }, { noExport: 'Install the renderer.' },
  { problem: { kind: 'build' as const, text: 'Failed', at: null } },
])('shows the reason an export click cannot start after the pane changes to %j', (patch) => {
  const { film, start } = pane('editor')
  film.change(patch)
  start()
  expect(film.state.exporting).toMatchObject({ state: 'failed', text: expect.stringMatching(/\w+/) })
})

it('reports a click while there is no build to export', () => {
  const { film, start } = pane('editor')
  Object.assign(film, { built: null })
  start()
  expect(film.state.exporting).toMatchObject({ state: 'failed', text: expect.stringMatching(/preview/i) })
})

it('selects a requested composition without waiting for a build that needs a selection', async () => {
  const { film } = pane('editor')
  const stop = new AbortController()
  film.change({ project: '', compositions: [film.built.composition], building: true, open: null, revision: null })
  film.choose = vi.fn(() => film.change(showing(film.built)))
  vi.useFakeTimers()
  const reply = work.runTool!(film, {
    kind: 'tool', feature: 'video', id: 'pick', session: film.session, tool: 'video_open', args: { composition: 'Intro' },
  }, stop.signal)
  try {
    await vi.advanceTimersByTimeAsync(250)
    expect(film.choose).toHaveBeenCalledWith('Intro')
    expect(await reply).toHaveProperty('text')
  } finally {
    stop.abort()
    vi.useRealTimers()
    await reply
  }
})

it('withdraws a pending export during the input check and leaves the project free', async () => {
  const { film } = pane('agent')
  film.change({ project: '' })
  const stop = new AbortController()
  film.settled.mockImplementationOnce(async () => { stop.abort(); return false })
  const answer = await work.runTool!(film, {
    kind: 'tool', feature: 'video', id: 'export', session: film.session, tool: 'video_export', args: {},
  }, stop.signal)
  expect(film.settled).toHaveBeenCalledOnce()
  expect(answer).toHaveProperty('error')
  expect(film.state.exporting).toBeNull()
})

it('never answers from a film that could not be checked against the disk', async () => {
  const { film } = pane('agent')
  film.change({ project: '' })
  film.settled.mockResolvedValue(false)
  const answer = await work.runTool(film, {
    kind: 'tool', feature: 'video', id: 'frames', session: film.session, tool: 'video_frames', args: { frames: [0] },
  }, new AbortController().signal)
  expect(answer).toMatchObject({ error: expect.stringMatching(/could not check/) })
})
