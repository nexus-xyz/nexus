import { expect, it, vi } from 'vitest'
import type { FilmState } from '@shared/contract'
import { filmTool, type FilmTools } from './tools'
import type { ExportJob } from './export'

function project() {
  const open = { id: 'Intro', width: 640, height: 360, fps: 29.97, duration: 24 }
  const state: FilmState = {
    session: 's', none: null, projects: [{ path: 'movie', name: 'Movie' }], project: 'movie',
    compositions: [open], open, revision: 'aabbccdd', building: false, problem: null,
    timeline: { source: 'seen', scenes: [{ id: 's', name: 'Opening', from: 0, to: 18 }], sounds: [] },
    versions: [], showing: null, exporting: null, noExport: null,
  }
  const job: ExportJob = { id: 'job', state: 'working', part: 0.3, file: '', text: null, composition: open.id, revision: 'aabbccdd' }
  const film = {
    state: () => state, folder: 'movie', open: vi.fn(async () => {}),
    sheet: vi.fn<FilmTools['sheet']>(async () => Buffer.from([255, 216, 255, 217])),
    startExport: vi.fn(() => job),
    exportStatus: vi.fn((id: string, cancel: boolean) => id === job.id ? { ...job, state: cancel ? 'cancelled' as const : job.state } : null),
  } satisfies FilmTools
  return { state, film, ask: (tool: string, args: unknown = {}) => filmTool(film, 'video_' + tool, args) }
}

it('requires the person before any request can perform work', async () => {
  const { state, film, ask } = project()
  state.none = { why: 'ask' }
  for (const tool of ['open', 'frames', 'timeline', 'problems', 'export', 'export_status']) {
    expect(await ask(tool, tool === 'export_status' ? { id: 'job', cancel: true } : {})).toEqual({
      error: expect.stringContaining("Play this project's films"),
    })
  }
  for (const act of [film.open, film.sheet, film.startExport, film.exportStatus]) expect(act).not.toHaveBeenCalled()
})

it('only opens discovered projects and reports the result of the selection', async () => {
  const { state, film, ask } = project()
  for (const args of [{ path: '../movie' }, { path: '/movie' }, { path: 'elsewhere' }, { composition: 'Other' }, { composition: 1 }, { allow: true }])
    expect(await ask('open', args)).toHaveProperty('error')
  expect(film.open).not.toHaveBeenCalled()
  film.open.mockImplementation(async () => { state.revision = '1234abcd' })
  expect(await ask('open', { path: 'movie', composition: 'Intro' })).toMatchObject({ text: expect.stringMatching(/Intro.*1234abcd/) })
  expect(film.open).toHaveBeenCalledWith('movie', 'Intro')
})

it('samples the whole film, shifts edge windows and preserves exact frame order in one JPEG', async () => {
  const { ask, film, state } = project()
  expect(await ask('frames')).toEqual({
    text: expect.stringMatching(/Intro.*aabbccdd.*0, 5, 9, 14, 18, 23/), image: { data: '/9j/2Q==', mimeType: 'image/jpeg' },
  })
  await ask('frames', { around: 23, count: 4 })
  await ask('frames', { frames: [12, 1, 5], width: 320 })
  state.open!.duration = 1
  await ask('frames', { around: 0, count: 12 })
  expect(film.sheet.mock.calls).toEqual([
    ['aabbccdd', [0, 5, 9, 14, 18, 23], 480], ['aabbccdd', [20, 21, 22, 23], 480],
    ['aabbccdd', [12, 1, 5], 320], ['aabbccdd', [0], 480],
  ])
})

it('rejects invalid, ambiguous or oversized requests before any work', async () => {
  const { film, ask } = project()
  for (const args of [null, [], { frames: [] }, { frames: [1, 24] }, { frames: [1], count: 2 }, { frames: [1], around: 1 },
    { frames: Array(13).fill(0) }, { around: -1 }, { around: NaN }, { count: 2.5 }, { width: Infinity }, { width: '240' },
    { count: 13 }, { width: 1600, count: 12 }, { frames: [1.2] }, { count: 0 }, { extra: 1 }])
    expect(await ask('frames', args)).toHaveProperty('error')
  for (const args of [{}, { id: '' }, { id: 'job', cancel: 1 }, { id: 1 }]) expect(await ask('export_status', args)).toHaveProperty('error')
  expect(await ask('export', { file: 'other.mp4' })).toHaveProperty('error')
  expect(film.sheet).not.toHaveBeenCalled()
  expect(film.exportStatus).not.toHaveBeenCalled()
  expect(film.startExport).not.toHaveBeenCalled()
})

it('drops stale, failed and oversized sheets and explains a failed rebuild', async () => {
  const { state, film, ask } = project()
  film.sheet.mockResolvedValueOnce(null).mockResolvedValueOnce(Buffer.alloc(675_001)).mockImplementationOnce(async () => {
    state.revision = '1234abcd'
    return Buffer.from([255, 216, 255, 217])
  })
  for (let i = 0; i < 3; i++) expect(await ask('frames')).toEqual({ error: expect.stringContaining('retry') })
  state.problem = { kind: 'build', text: 'Syntax error', at: { file: 'src/title.tsx', line: 2, column: 4, component: null } }
  expect(await ask('problems')).toEqual({ text: expect.stringMatching(/Intro.*1234abcd.*Syntax error.*title.tsx/) })
  expect(await ask('frames')).toHaveProperty('error')
  expect(await ask('export')).toHaveProperty('error')
  expect(film.sheet).toHaveBeenCalledTimes(3)
  expect(film.startExport).not.toHaveBeenCalled()
})

it('labels partial observations and reports the original export revision after an edit', async () => {
  const { state, film, ask } = project()
  expect(await ask('timeline')).toEqual({ text: expect.stringMatching(/Intro.*aabbccdd.*29.97.*Partial.*Opening/s) })
  expect(await ask('export')).toEqual({ text: expect.stringMatching(/Intro.*aabbccdd.*job.*30%/) })
  expect(film.startExport).toHaveBeenCalledWith('Intro', 'aabbccdd')
  state.revision = '1234abcd'
  expect(await ask('export_status', { id: 'job', cancel: true })).toEqual({ text: expect.stringMatching(/Intro.*aabbccdd.*cancelled/) })
  expect(await ask('export_status', { id: 'other' })).toHaveProperty('error')
})

it('can select another discovered project after a build limitation but cannot bypass consent', async () => {
  const { ask, state, film } = project()
  state.projects.push({ path: '', name: 'Root' })
  state.none = { why: 'unsupported', text: 'Unsupported build step' }
  expect(await ask('open', { path: '', composition: '../bad' })).toHaveProperty('error')
  film.open.mockImplementation(async () => {
    state.project = ''
    state.none = { why: 'ask' }
  })
  expect(await ask('open', { path: '' })).toMatchObject({ error: expect.stringContaining("Play this project's films") })
  expect(film.open).toHaveBeenCalledOnce()
  for (const why of ['cloud', 'untrusted', 'ask'] as const) {
    state.none = { why }
    expect(await ask('open', { path: 'movie' })).toHaveProperty('error')
    expect(await ask('export')).toHaveProperty('error')
  }
  expect(film.open).toHaveBeenCalledOnce()
  expect(film.startExport).not.toHaveBeenCalled()
})

it('returns no picture after cancellation, a composition switch, or loss of trust', async () => {
  const { state, film } = project()
  const stop = new AbortController()
  for (const change of [
    () => { state.open!.id = 'Outro' },
    () => { stop.abort() },
    () => { state.none = { why: 'untrusted' } },
  ]) {
    film.sheet.mockImplementationOnce(async () => {
      change()
      return Buffer.from([255, 216, 255, 217])
    })
    const signal = film.sheet.mock.calls.length === 1 ? stop.signal : undefined
    expect(await filmTool(film, 'video_frames', {}, signal)).toHaveProperty('error')
  }
  expect(film.sheet).toHaveBeenCalledTimes(3)
})
