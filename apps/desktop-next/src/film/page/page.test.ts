import { afterEach, expect, it, vi } from 'vitest'
import type { ToPage } from '../../shared/film/messages'
import { deadline, painted } from './paint'
import { command, dimensions, request } from './protocol'

const composition = { id: 'A', width: 960, height: 540, fps: 30, duration: 180 }
const parts = { composition, revision: 'abcdef01', film: 'abcdef0123456789.js' }

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('rejects malformed requests, out-of-film frames and oversized captures', () => {
  const data = { kind: 'sheet', id: 1, frames: [0, 93, 179], width: 480, columns: 2, numbers: true, parts } as const
  const sheet: ToPage = { ...data, frames: [...data.frames] }
  expect(request(sheet)).toBe(true)
  expect(dimensions(sheet)).toEqual({ tile: 270, width: 960, height: 540 })
  expect(request({ ...sheet, frames: [180] })).toBe(false)
  expect(request({ ...sheet, frames: new Array(3) })).toBe(false)
  expect(request({ ...sheet, columns: 1000 })).toBe(false)
  expect(request({ ...sheet, parts: { ...parts, film: '../' + parts.film } })).toBe(false)
  expect(command({ kind: 'loop', range: { from: 1, to: 1 } })).toBe(false)
  expect(command({ kind: 'volume', volume: NaN, muted: true })).toBe(false)
  expect(command({ kind: 'rate', rate: Infinity })).toBe(false)
})

function frames() {
  vi.stubGlobal('document', { fonts: { ready: Promise.resolve(), status: 'loaded' } })
  vi.stubGlobal('window', { remotion_delayRenderHandles: [] })
  const callbacks = new Map<number, () => void>()
  let id = 0
  vi.stubGlobal('requestAnimationFrame', (fn: () => void) => callbacks.set(++id, fn) && id)
  vi.stubGlobal('cancelAnimationFrame', (key: number) => callbacks.delete(key))
  return () => {
    const batch = Array.from(callbacks.values())
    callbacks.clear()
    batch.forEach((run) => run())
  }
}

function screen() {
  let playing = false
  return {
    node: { querySelectorAll: () => [] } as unknown as HTMLDivElement,
    ...parts, frame: 0, broken: false, waiting: false, render: vi.fn(),
    player: {
      play: () => { playing = true }, pause: () => { playing = false }, isPlaying: () => playing,
      seekTo: vi.fn(), setVolume: vi.fn(), mute: vi.fn(), unmute: vi.fn(),
      addEventListener: vi.fn(), removeEventListener: vi.fn(),
    },
  }
}

it('counts two ticks after the commit and waits for both fonts and decoded images', async () => {
  const tick = frames()
  let committed = false
  let ready!: () => void
  let decoded!: () => void
  const fonts = new Promise<void>((resolve) => { ready = resolve })
  const image = new Promise<void>((resolve) => { decoded = resolve })
  vi.stubGlobal('document', { fonts: { ready: fonts } })
  const picture = { src: 'picture', decode: () => image }
  const stage = { querySelectorAll: (name: string) => name === 'img' ? [picture] : [] }
  const finish = vi.fn()
  const done = painted(stage as unknown as HTMLDivElement, () => committed, new AbortController().signal).then(finish)
  tick()
  tick()
  committed = true
  tick()
  ready()
  await Promise.resolve()
  expect(finish).not.toHaveBeenCalled()
  tick()
  await Promise.resolve()
  expect(finish).not.toHaveBeenCalled()
  decoded()
  await advance(tick)
  await advance(tick)
  await done
  expect(finish).toHaveBeenCalledOnce()
})

async function advance(tick: () => void) {
  await new Promise<void>((resolve) => setImmediate(resolve))
  tick()
  await new Promise<void>((resolve) => setImmediate(resolve))
}

it('counts two ticks after revealing a mounted film, including a late hold and font load', async () => {
  const tick = frames()
  const holds: number[] = []
  const fonts = { ready: Promise.resolve(), status: 'loaded' }
  vi.stubGlobal('window', { remotion_delayRenderHandles: holds })
  vi.stubGlobal('document', { fonts })
  const reveal = vi.fn()
  const finish = vi.fn()
  const done = painted(screen().node, () => true, new AbortController().signal, reveal).then(finish)
  await advance(tick)
  expect(reveal).toHaveBeenCalledOnce()
  holds.push(1)
  await advance(tick)
  expect(finish).not.toHaveBeenCalled()
  holds.pop()
  fonts.status = 'loading'
  await advance(tick)
  await advance(tick)
  expect(finish).not.toHaveBeenCalled()
  fonts.status = 'loaded'
  await advance(tick)
  expect(finish).not.toHaveBeenCalled()
  await advance(tick)
  await done
  expect(finish).toHaveBeenCalledOnce()
})

it('fails when a render hold never clears', async () => {
  vi.useFakeTimers()
  const tick = frames()
  vi.stubGlobal('window', { remotion_delayRenderHandles: [1] })
  const { controller } = deadline(new AbortController().signal, 5000)
  const result = expect(painted(screen().node, () => true, controller.signal)).rejects.toThrow('in time')
  tick()
  tick()
  await vi.advanceTimersByTimeAsync(5000)
  await result
})

it('decodes each picture once and rejects a font error without publishing', async () => {
  const tick = frames()
  const fonts = Object.assign(new EventTarget(), { status: 'loaded', ready: Promise.resolve() })
  vi.stubGlobal('document', { fonts })
  const image = { src: 'a', decode: vi.fn(async () => {}) }
  const node = { querySelectorAll: (name: string) => name === 'img' ? [image] : [] } as unknown as HTMLElement
  const signal = new AbortController().signal
  const result = painted(node, () => true, signal)
  await advance(tick)
  await advance(tick)
  await result
  expect(image.decode).toHaveBeenCalledOnce()
  const failed = expect(painted(node, () => true, signal)).rejects.toThrow('fonts')
  fonts.dispatchEvent(new Event('loadingerror'))
  await failed
})
