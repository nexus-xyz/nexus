import { afterEach, expect, it, vi } from 'vitest'
import { isFromFilm, type FromFilm, type ToFilm, type ToPage } from '../../shared/film/messages'
import { clock } from './clock'
import { deadline, painted } from './paint'
import { area, bounds } from './point'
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

it('clips points and drags to the picture in both letterbox directions', () => {
  const image = bounds({ width: 800, height: 800 }, composition)
  expect(area({ x: 0, y: 0, width: 800, height: 175 }, image)).toBeNull()
  expect(area({ x: 400, y: 0, width: 800, height: 400 }, image)).toEqual({ x: 0.5, y: 0, width: 0.5, height: 0.5 })
  const wide = bounds({ width: 2000, height: 540 }, composition)
  expect(area({ x: 0, y: 0, width: 2000, height: 540 }, wide)).toEqual({ x: 0, y: 0, width: 1, height: 1 })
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

it('acknowledges only the newest seek, after a matching commit, and resets on port replacement', async () => {
  const tick = frames()
  const messages: FromFilm[] = []
  const transport = clock((message) => messages.push(message))
  const stage = screen()
  transport.resume(stage)
  transport.change({ kind: 'seek', seq: 2, frame: 50 })
  transport.change({ kind: 'seek', seq: 3, frame: 93 })
  transport.change({ kind: 'seek', seq: 1, frame: 12 })
  await Promise.resolve()
  expect(stage.player.seekTo.mock.calls).toEqual([[93]])
  expect(messages.at(-1)).toMatchObject({ seq: 0, frame: 0 })
  transport.commit(50, 0)
  expect(messages.at(-1)).toMatchObject({ seq: 0 })
  stage.frame = 93
  transport.commit(93, 50)
  await advance(tick)
  expect(messages.at(-1)).toMatchObject({ seq: 0 })
  await advance(tick)
  expect(messages.at(-1)).toMatchObject({ seq: 3, frame: 93 })
  transport.reconnect()
  transport.change({ kind: 'seek', seq: 1, frame: 1000 })
  await Promise.resolve()
  expect(stage.player.seekTo).toHaveBeenLastCalledWith(179)
  expect(messages.every(isFromFilm)).toBe(true)
  transport.close()
})

it('holds playback on a swap, restores settings and stops the heartbeat on close', () => {
  frames()
  vi.useFakeTimers()
  const post = vi.fn()
  const transport = clock(post)
  const before = screen()
  transport.resume(before)
  transport.change({ kind: 'rate', rate: 2 })
  transport.change({ kind: 'volume', volume: 0.25, muted: true })
  transport.change({ kind: 'play' })
  post.mockClear()
  vi.advanceTimersByTime(1000)
  expect(post).toHaveBeenCalledTimes(2)
  transport.hold()
  expect(before.player.isPlaying()).toBe(false)
  const next = { ...screen(), revision: 'abcdef02', frame: 32 }
  transport.resume(next)
  expect(next.player.isPlaying()).toBe(true)
  expect(next.player.setVolume).toHaveBeenCalledWith(0.25)
  expect(next.player.mute).toHaveBeenCalled()
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ revision: next.revision, rate: 2, frame: 32 }))
  transport.close()
  expect(vi.getTimerCount()).toBe(0)
})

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

it('holds the newest seek until the replacement player is ready', async () => {
  const tick = frames()
  const post = vi.fn()
  const transport = clock(post)
  const before = screen()
  transport.resume(before)
  transport.change({ kind: 'play' })
  transport.hold()
  transport.change({ kind: 'seek', seq: 1, frame: 23 })
  tick()
  expect(before.player.seekTo).not.toHaveBeenCalled()
  const after = { ...screen(), revision: 'abcdef02' }
  transport.resume(after)
  await Promise.resolve()
  expect(after.player.seekTo).toHaveBeenCalledWith(23)
  after.frame = 23
  transport.commit(23, 0)
  await advance(tick)
  expect(post).not.toHaveBeenCalledWith(expect.objectContaining({ seq: 1 }))
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 1, frame: 23, revision: 'abcdef02' }))
  await Promise.resolve()
  expect(after.player.isPlaying()).toBe(true)
  transport.close()
})

async function advance(tick: () => void) {
  await new Promise<void>((resolve) => setImmediate(resolve))
  tick()
  await new Promise<void>((resolve) => setImmediate(resolve))
}

it('interrupts a paint immediately and reuses only a confirmed picture', async () => {
  const tick = frames()
  const post = vi.fn()
  const transport = clock(post)
  const stage = screen()
  transport.resume(stage)
  const seek = async (seq: number, frame: number) => {
    transport.change({ kind: 'seek', seq, frame })
    await Promise.resolve()
  }
  await seek(1, 12)
  stage.frame = 12
  transport.commit(12, 0)
  await advance(tick)
  await seek(2, 24)
  expect(stage.player.seekTo).toHaveBeenLastCalledWith(24)
  stage.frame = 24
  transport.commit(24, 12)
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 0 }))
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 2, frame: 24 }))
  await seek(3, 24)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 3, frame: 24 }))
  expect(stage.player.seekTo).toHaveBeenCalledTimes(2)
  transport.close()
})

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

it('shares a pending paint between seeks to the same frame', async () => {
  const tick = frames()
  const post = vi.fn()
  const transport = clock(post)
  const stage = screen()
  transport.resume(stage)
  transport.change({ kind: 'seek', frame: 40, seq: 1 })
  await Promise.resolve()
  stage.frame = 40
  transport.commit(40, 0)
  await advance(tick)
  transport.change({ kind: 'seek', frame: 40, seq: 2 })
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ frame: 40, seq: 2 }))
  expect(stage.player.seekTo).toHaveBeenCalledOnce()
  transport.close()
})

it('does not reuse a previously drawn frame during a new render hold', async () => {
  const tick = frames()
  const post = vi.fn()
  const transport = clock(post)
  const stage = screen()
  transport.resume(stage)
  vi.stubGlobal('window', { remotion_delayRenderHandles: [1] })
  transport.change({ kind: 'seek', frame: 0, seq: 1 })
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 0 }))
  vi.stubGlobal('window', { remotion_delayRenderHandles: [] })
  await advance(tick)
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 1 }))
  transport.close()
})

it('times out a seek that never commits without acknowledging its sequence', async () => {
  vi.useFakeTimers()
  frames()
  const post = vi.fn()
  const fail = vi.fn()
  const transport = clock(post, fail)
  transport.resume(screen())
  transport.change({ kind: 'seek', frame: 40, seq: 1 })
  await vi.advanceTimersByTimeAsync(5000)
  expect(fail).toHaveBeenCalledWith(parts.revision, expect.objectContaining({ message: expect.stringContaining('in time') }))
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 0 }))
  transport.close()
  expect(vi.getTimerCount()).toBe(0)
})

it('starts only the newest waiting drag destination when the previous frame commits', async () => {
  const tick = frames()
  const post = vi.fn()
  const transport = clock(post)
  const stage = screen()
  transport.resume(stage)
  for (const seq of [1, 2, 3, 4]) {
    transport.change({ kind: 'seek', frame: seq * 10, seq, drag: true })
    await Promise.resolve()
  }
  expect(stage.player.seekTo.mock.calls).toEqual([[10]])
  stage.frame = 10
  transport.commit(10, 0)
  await Promise.resolve()
  expect(stage.player.seekTo.mock.calls).toEqual([[10], [40]])
  stage.frame = 40
  transport.commit(40, 10)
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 0 }))
  await advance(tick)
  expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ seq: 4, frame: 40 }))
  transport.close()
})

it('flushes the final pointer-up even when it repeats the last queued drag', async () => {
  frames()
  const transport = clock(vi.fn())
  const stage = screen()
  transport.resume(stage)
  for (const [seq, frame, drag] of [[1, 20, true], [2, 30, true], [3, 40, true], [4, 40, false]] as const) {
    transport.change({ kind: 'seek', seq, frame, drag })
    await Promise.resolve()
  }
  expect(stage.player.seekTo.mock.calls).toEqual([[20], [40]])
  expect(command({ kind: 'seek', seq: 5, frame: 0, drag: 1 } as unknown as ToFilm)).toBe(false)
  transport.close()
})
