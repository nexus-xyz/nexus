import { afterEach, expect, it, vi } from 'vitest'
import { Painter } from './painter'
import { paint, putPixels } from './paint'

vi.mock('./paint', () => ({ paint: vi.fn(), putPixels: vi.fn(), pixels: () => ({ data: new Uint8ClampedArray(4) }) }))

afterEach(() => {
  vi.clearAllMocks()
  vi.unstubAllGlobals()
})

function setup() {
  const worker = { postMessage: vi.fn(), terminate: vi.fn(), onmessage: vi.fn(), onerror: vi.fn() }
  vi.stubGlobal('Worker', class { constructor() { return worker } })
  const canvas = {} as HTMLCanvasElement
  const painter = new Painter()
  const reply = (index: number) => {
    const image = {}
    worker.onmessage({ data: { id: worker.postMessage.mock.calls[index]![0].id, image } })
    return image
  }
  return { painter, worker, canvas, reply }
}

it('applies what is current and drops what is not, in any order', async () => {
  const { painter, canvas, reply } = setup()
  let current = true
  const first = painter.draw(canvas, 'dark', () => current)
  const second = painter.draw(canvas, 'sepia', () => true)
  await Promise.resolve()
  current = false
  const fresh = reply(1)
  reply(0)
  await Promise.all([first, second])
  expect(putPixels).toHaveBeenCalledExactlyOnceWith(canvas, fresh)
  expect(paint).not.toHaveBeenCalled()
  painter.close()
})

it('finishes pending pages locally after worker failure and skips light paper', async () => {
  const { painter, worker, canvas } = setup()
  await painter.draw(canvas, 'light', () => true)
  expect(worker.postMessage).not.toHaveBeenCalled()
  const pending = painter.draw(canvas, 'dark', () => true)
  await Promise.resolve()
  worker.onerror()
  await pending
  expect(paint).toHaveBeenCalledExactlyOnceWith(canvas, 'dark')
  expect(worker.terminate).toHaveBeenCalledOnce()
  await painter.draw(canvas, 'sepia', () => true)
  expect(paint).toHaveBeenLastCalledWith(canvas, 'sepia')
  expect(worker.postMessage).toHaveBeenCalledOnce()
})

it('falls back when the worker stops replying', async () => {
  vi.useFakeTimers()
  try {
    const { painter, worker, canvas } = setup()
    const pending = painter.draw(canvas, 'sepia', () => true)
    await Promise.resolve()
    await vi.runAllTimersAsync()
    await pending
    expect(worker.terminate).toHaveBeenCalledOnce()
    expect(paint).toHaveBeenCalledExactlyOnceWith(canvas, 'sepia')
  } finally {
    vi.useRealTimers()
  }
})
