import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { hurry } from './unseen'

beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { vi.useRealTimers() })

function screen() {
  const calls = new Map<number, FrameRequestCallback>()
  let last = 0
  const on = {
    requestAnimationFrame: (call: FrameRequestCallback) => (calls.set(++last, call), last),
    cancelAnimationFrame: (id: number) => void calls.delete(id),
  }
  const draw = () => {
    for (const [id, call] of [...calls]) {
      calls.delete(id)
      call(1)
    }
  }
  return { on, draw }
}

it('goes on without a picture that does not come, and once only', () => {
  const { on, draw } = screen()
  hurry(on)
  const call = vi.fn()
  on.requestAnimationFrame(call)
  vi.advanceTimersByTime(60)
  expect(call).toHaveBeenCalledOnce()
  draw()
  expect(call).toHaveBeenCalledOnce()
})
it('waits for the picture when it comes, and leaves no timer', () => {
  const { on, draw } = screen()
  hurry(on)
  const call = vi.fn()
  on.requestAnimationFrame(call)
  draw()
  vi.advanceTimersByTime(60)
  expect(call).toHaveBeenCalledExactlyOnceWith(1)
})
it('takes one back, also after the reader is seen, and then waits for pictures alone', () => {
  const { on } = screen()
  const seen = hurry(on)
  const [gone, waits] = [vi.fn(), vi.fn()]
  const id = on.requestAnimationFrame(gone)
  seen()
  on.cancelAnimationFrame(id)
  on.requestAnimationFrame(waits)
  vi.advanceTimersByTime(1000)
  expect(gone).not.toHaveBeenCalled()
  expect(waits).not.toHaveBeenCalled()
})
