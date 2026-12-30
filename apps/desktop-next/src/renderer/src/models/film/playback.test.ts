import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { Playback } from './playback'

const film = { id: 'Short', duration: 100, fps: 25, width: 320, height: 180 }
const revision = 'a1234567'
const clock = { kind: 'clock', revision, frame: 10, sent: 1000, seq: 0, playing: false, rate: 1, waiting: false }
const frames = new Map<number, FrameRequestCallback>()
let next = 0
beforeEach(() => {
  vi.useFakeTimers()
  vi.setSystemTime(1000)
  vi.stubGlobal('cancelAnimationFrame', (id: number) => frames.delete(id))
  vi.stubGlobal('requestAnimationFrame', (fn: FrameRequestCallback) => {
    frames.set(++next, fn)
    return next
  })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  frames.clear()
})

async function page() {
  const playback = new Playback(revision, film)
  const events = { picked: vi.fn(), key: vi.fn() }
  const port = Object.assign(new EventTarget(), { onmessage: null, close: vi.fn(), postMessage: vi.fn() }) as unknown as MessagePort
  const end = playback.connect(revision, film, async () => port, events)
  await Promise.resolve()
  await Promise.resolve()
  const send = (data: unknown) => port.onmessage!(new MessageEvent('message', { data }))
  send(clock)
  return { playback, events, port, send, end }
}

test('playback moves the playhead without a control update and goes idle when buffering or paused', async () => {
  const { playback, send, end, port } = await page()
  const update = vi.fn()
  const draw = vi.fn()
  playback.subscribe(update)
  playback.draw(draw)
  send({ ...clock, playing: true })
  expect(frames.size).toBe(1)
  vi.setSystemTime(1400)
  const tick = frames.get(next)!
  frames.delete(next)
  tick(400)
  expect(draw).toHaveBeenLastCalledWith(20)
  send({ ...clock, frame: 20, playing: true, sent: 1400 })
  expect(update).toHaveBeenCalledTimes(1)
  send({ ...clock, frame: 20, playing: true, waiting: true, sent: 1400 })
  expect(frames.size).toBe(0)
  send({ ...clock, frame: 20, sent: 1400 })
  expect(vi.getTimerCount()).toBe(0)
  end()
  expect(port.close).toHaveBeenCalledOnce()
  expect(port.onmessage).toBeNull()
})

test('the playhead follows a drag at once, while the settled frame waits for the film', async () => {
  const { playback, port, send, end } = await page()
  const draw = vi.fn()
  const note = vi.fn()
  playback.draw(draw)
  const seqs = [40, 55, 70].map((frame) => {
    playback.seek(frame, true)
    for (const [id, tick] of [...frames]) {
      frames.delete(id)
      tick(0)
    }
    expect(draw).toHaveBeenLastCalledWith(frame)
    expect(playback.settled).toBe(10)
    return vi.mocked(port.postMessage).mock.lastCall![0].seq
  })
  draw.mockClear()
  // A late answer to an earlier point of the drag must not pull the playhead back.
  send({ ...clock, frame: 40, seq: seqs[0] })
  expect(draw).not.toHaveBeenCalled()
  expect(playback.frame()).toBe(70)
  playback.pauseAt(note)
  expect(note).not.toHaveBeenCalled()
  send({ ...clock, frame: 70, seq: seqs[2] })
  expect(playback.settled).toBe(70)
  expect(note).toHaveBeenCalledWith(70)
  for (const [frame] of draw.mock.calls) expect(frame).toBe(70)
  end()
})

test('a note during playback waits for a paused frame and a pick must match the displayed frame', async () => {
  const { playback, send, events, port, end } = await page()
  const note = vi.fn()
  send({ ...clock, playing: true })
  playback.pauseAt(note)
  expect(port.postMessage).toHaveBeenLastCalledWith({ kind: 'pause' })
  expect(note).not.toHaveBeenCalled()
  send({ ...clock, frame: 16 })
  expect(note).toHaveBeenCalledWith(16)
  const picked = { kind: 'picked', frame: 16, revision, area: { x: 0, y: 0, width: 0.2, height: 1 }, element: null }
  send(picked)
  playback.point('area')
  send({ ...picked, frame: 15 })
  expect(events.picked).not.toHaveBeenCalled()
  send(picked)
  expect(events.picked).toHaveBeenCalledWith(picked)
  expect(playback.get().point).toBeNull()
  end()
})

test('a missed seek times out and disconnects without accepting stale clocks', async () => {
  const { playback, port, send, end } = await page()
  playback.seek(70)
  send({ ...clock, frame: 55 })
  vi.advanceTimersByTime(5000)
  expect(playback.get()).toMatchObject({ lost: true, ready: false })
  expect(port.close).toHaveBeenCalledOnce()
  end()
  expect(vi.getTimerCount()).toBe(0)
})

test('a port delivered to a closed pane is immediately released', async () => {
  const later = Promise.withResolvers<MessagePort>()
  const close = vi.fn()
  const playback = new Playback(revision, film)
  const end = playback.connect(revision, film, () => later.promise, { picked: vi.fn(), key: vi.fn() })
  end()
  later.resolve({ close } as unknown as MessagePort)
  await later.promise
  await Promise.resolve()
  expect(close).toHaveBeenCalledOnce()
  expect(vi.getTimerCount()).toBe(0)
})

test('a page that disappears stops the animation and releases the port', async () => {
  const { playback, port, send, end } = await page()
  send({ ...clock, playing: true })
  port.dispatchEvent(new Event('close'))
  expect(playback.get()).toMatchObject({ lost: true, ready: false, playing: false })
  expect(frames.size).toBe(0)
  expect(vi.getTimerCount()).toBe(0)
  end()
  expect(port.close).toHaveBeenCalledOnce()
})

test('a note right after Play cannot use the frame from before the press', async () => {
  const { playback, send, port, end } = await page()
  const note = vi.fn()
  playback.play(true)
  playback.pauseAt(note)
  expect(port.postMessage).toHaveBeenLastCalledWith({ kind: 'pause' })
  send({ ...clock, frame: 11, playing: true })
  expect(note).not.toHaveBeenCalled()
  send({ ...clock, frame: 12 })
  expect(note).toHaveBeenCalledWith(12)
  end()
})

function channel() {
  const postMessage = vi.fn()
  const port = Object.assign(new EventTarget(), { onmessage: null, close: vi.fn(), postMessage }) as unknown as MessagePort
  const send = (data: unknown) => port.onmessage!(new MessageEvent('message', { data }))
  return { port, send, postMessage }
}

test('only the newest seek goes to a late port, and its answer releases the clock', async () => {
  const playback = new Playback(revision, film)
  const next = channel()
  playback.seek(20)
  const stop = playback.connect(revision, film, async () => next.port, { key: vi.fn(), picked: vi.fn() })
  playback.seek(48)
  playback.step(2)
  await vi.advanceTimersByTimeAsync(0)
  const seeks = next.postMessage.mock.calls.map(([message]) => message).filter((message) => message.kind === 'seek')
  expect(seeks).toEqual([{ kind: 'seek', frame: 50, seq: expect.any(Number) }])
  next.send(clock)
  expect(playback.get().ready).toBe(false)
  next.send({ ...clock, frame: 50, seq: seeks[0].seq })
  expect(playback.frame()).toBe(50)
  expect(playback.get().ready).toBe(true)
  stop()
})

test('a renewed page gets the latest position, controls and play intent without waiting for a manual retry', async () => {
  const playback = new Playback(revision, film)
  const first = channel()
  const next = channel()
  const open = vi.fn().mockResolvedValueOnce(first.port).mockResolvedValue(next.port)
  const stop = playback.connect(revision, film, open, { key: vi.fn(), picked: vi.fn() })
  await vi.advanceTimersByTimeAsync(0)
  first.send(clock)
  playback.play(true)
  playback.rate(1.5)
  playback.volume(0.4, true)
  playback.range({ from: 12, to: 60 })
  playback.repeat(true)
  playback.seek(33)
  first.port.dispatchEvent(new Event('close'))
  expect(open).toHaveBeenCalledTimes(2)
  playback.seek(45)
  await vi.advanceTimersByTimeAsync(0)
  const commands = next.postMessage.mock.calls.map(([message]) => message)
  expect(commands).toEqual(expect.arrayContaining([
    { kind: 'volume', muted: true, volume: 0.4 }, { kind: 'rate', rate: 1.5 },
    { kind: 'loop', range: { from: 12, to: 60 } }, { kind: 'play' }, { kind: 'seek', frame: 45, seq: expect.any(Number) },
  ]))
  const seq = commands.find((message) => message.kind === 'seek').seq
  next.send({ ...clock, seq, frame: 45, rate: 1.5, playing: true })
  expect(playback.get()).toMatchObject({ lost: false, ready: true, playing: true })
  expect(playback.frame()).toBe(45)
  stop()
  expect(vi.getTimerCount()).toBe(0)
})

test('absent ports back off to two seconds and stop reopening when the pane closes', async () => {
  const playback = new Playback(revision, film)
  const open = vi.fn(async () => null)
  const stop = playback.connect(revision, film, open, { key: vi.fn(), picked: vi.fn() })
  await vi.advanceTimersByTimeAsync(10000)
  const count = open.mock.calls.length
  expect(count).toBeGreaterThan(5)
  expect(count).toBeLessThan(16)
  await vi.advanceTimersByTimeAsync(4000)
  expect(open).toHaveBeenCalledTimes(count + 2)
  stop()
  await vi.advanceTimersByTimeAsync(4000)
  expect(open).toHaveBeenCalledTimes(count + 2)
  expect(vi.getTimerCount()).toBe(0)
})

test('Escape cancels pointing even while the page is still pausing', async () => {
  const { playback, send, end } = await page()
  send({ ...clock, playing: true })
  playback.point('area')
  expect(playback.get().point).toBe('area')
  playback.point(null)
  send({ ...clock, frame: 11 })
  expect(playback.get().point).toBeNull()
  end()
})

test('a late clock cannot reverse a pause or speed change on the next page', async () => {
  const first = channel()
  const next = channel()
  const playback = new Playback(revision, film)
  const open = vi.fn().mockResolvedValueOnce(first.port).mockResolvedValue(next.port)
  const stop = playback.connect(revision, film, open, { key: vi.fn(), picked: vi.fn() })
  await vi.advanceTimersByTimeAsync(0)
  first.send({ ...clock, playing: true })
  playback.play(false)
  playback.rate(2)
  first.send({ ...clock, playing: true, frame: 11 })
  first.port.dispatchEvent(new Event('close'))
  await vi.advanceTimersByTimeAsync(0)
  expect(next.postMessage).toHaveBeenCalledWith({ kind: 'pause' })
  expect(next.postMessage).toHaveBeenCalledWith({ kind: 'rate', rate: 2 })
  expect(next.postMessage).toHaveBeenCalledWith(expect.objectContaining({ kind: 'seek', frame: 11 }))
  stop()
})

test('a note after Play and Pause waits for the film to answer both', async () => {
  const { playback, send, end } = await page()
  const note = vi.fn()
  playback.play(true)
  playback.play(false)
  playback.pauseAt(note)
  expect(note).not.toHaveBeenCalled()
  send({ ...clock, frame: 11, playing: true })
  expect(note).not.toHaveBeenCalled()
  send({ ...clock, frame: 12 })
  expect(note).toHaveBeenCalledExactlyOnceWith(12)
  end()
})
