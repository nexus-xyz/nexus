import { afterEach, expect, test, vi } from 'vitest'
import type { FilmState } from '@shared/contract'
import { isFromFilm, type FromFilm } from '@shared/film/messages'
import { filmCall, filmPort, sampleFilm } from './filmSample'

const session = 'test'
const tell = vi.fn<(state: FilmState) => void>()
const call = (name: string, params = {}) => filmCall('app.film.' + name, { session, ...params }, tell)
afterEach(() => {
  call('watch', { on: false })
  vi.unstubAllGlobals()
  vi.useRealTimers()
  tell.mockClear()
})

test('a session must have a film before it can connect, and closing drops it', () => {
  vi.stubGlobal('location', { search: '?film=ask' })
  call('watch', { on: true })
  expect(filmPort(session)).toBeNull()
  call('allow', { project: 'films' })
  expect(tell.mock.lastCall?.[0].open?.id).toBe('Orbit')
  const port = filmPort(session)
  expect(port).toBeTruthy()
  port?.close()
  call('watch', { on: false })
  expect(filmPort(session)).toBeNull()
})

test('the sample page speaks the port protocol and ignores overtaken seeks', async () => {
  call('watch', { on: true })
  const port = filmPort(session)!
  const next = () => new Promise<FromFilm>((resolve) => {
    port.onmessage = (event) => resolve(event.data)
  })
  try {
    expect(isFromFilm(await next())).toBe(true)
    port.postMessage({ kind: 'seek', frame: 90, seq: 3 })
    expect(await next()).toMatchObject({ frame: 90, seq: 3, playing: false })
    port.postMessage({ kind: 'seek', frame: 4, seq: 2 })
    port.postMessage({ kind: 'rate', rate: 0.5 })
    expect(await next()).toMatchObject({ rate: 0.5, frame: 90, seq: 3 })
  } finally {
    port.close()
  }
})

test('a restore must include all reviewed paths and undo works only once', () => {
  call('watch', { on: true })
  call('showVersion', { version: '2' })
  expect(tell.mock.lastCall?.[0].showing).toBe('2')
  const changes = call('changes') as { path: string }[]
  const seen = changes.map((entry) => entry.path)
  expect(call('restore', { seen: seen.slice(1) })).toMatchObject({ done: false })
  expect(call('restore', { seen })).toMatchObject({ done: true })
  expect(tell.mock.lastCall?.[0].showing).toBeNull()
  expect(call('undoRestore')).toMatchObject({ done: true })
  expect(call('undoRestore')).toMatchObject({ done: false })
})

test('cancel and close stop export progress', () => {
  vi.useFakeTimers()
  call('watch', { on: true })
  call('export')
  vi.advanceTimersByTime(300)
  const part = tell.mock.lastCall![0].exporting!.part
  vi.advanceTimersByTime(600)
  expect(tell.mock.lastCall![0].exporting!.part).toBeGreaterThan(part)
  call('cancelExport')
  vi.advanceTimersByTime(5000)
  expect(tell.mock.lastCall![0].exporting!.state).toBe('cancelled')
  call('export')
  call('watch', { on: false })
  expect(vi.getTimerCount()).toBe(0)
})

test('the stress shots exercise aspect ratio, density, truncation and hours', () => {
  const sample = (name: string) => sampleFilm(session, name)
  const portrait = sample('portrait').open!
  expect(portrait.width / portrait.height).toBe(9 / 16)
  const dense = sample('dense').timeline!
  expect(dense.scenes).toHaveLength(300)
  expect(dense.sounds).toHaveLength(60)
  expect(dense.sounds.filter((clip) => clip.track === 'music' && clip.from === 0).length).toBeGreaterThan(3)
  const long = sample('long-names')
  expect(long.open!.id.length).toBeGreaterThan(80)
  expect(long.timeline!.sounds[0]!.name.length).toBeGreaterThan(80)
  const hour = sample('hour').open!
  expect(hour.duration / hour.fps).toBe(3600)
})

test('portrait thumbnails draw readable type on both light and dark scenes', () => {
  const letters: string[] = []
  const canvas = {
    width: 0, height: 0, toDataURL: () => 'image',
    getContext() {
      let saved = ''
      let paper = ''
      return {
        fillStyle: '', setTransform() {}, translate() {}, beginPath() {}, ellipse() {}, stroke() {}, arc() {}, fill() {},
        save() { saved = this.fillStyle },
        restore() { this.fillStyle = saved },
        fillRect() { paper = this.fillStyle },
        fillText(text: string) { if (this.fillStyle !== paper) letters.push(text) },
      }
    },
  }
  vi.stubGlobal('document', { createElement: () => canvas })
  vi.stubGlobal('location', { search: '?film=portrait' })
  const state = call('watch', { on: true }) as FilmState
  call('pictures', { frames: [0, 180], revision: state.revision, width: 90 })
  expect(canvas.height).toBe(160)
  expect(letters).toContain('Dawn')
  expect(letters).toContain('Orbit')
})

test('a dismissed sample export cannot hide the result of a later job', () => {
  vi.useFakeTimers()
  call('watch', { on: true })
  call('export')
  const first = tell.mock.lastCall![0].exporting!.id
  call('cancelExport')
  call('export')
  const second = tell.mock.lastCall![0].exporting!.id
  expect(second).not.toBe(first)
  vi.advanceTimersByTime(5000)
  expect(tell.mock.lastCall![0].exporting).toMatchObject({ id: second, state: 'done' })
})
