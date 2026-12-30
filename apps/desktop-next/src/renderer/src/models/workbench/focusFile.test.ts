import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { focusFile, takeFocus, useCursor } from './files'

const keys = new EventTarget()
const focus = vi.fn()
beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('window', keys)
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  useCursor.setState({ path: undefined, asked: -Infinity })
  focus.mockClear()
})

it('gives a file its asked focus once, also when it is drawn after the ask', () => {
  focusFile('a.ipynb')
  const stop = takeFocus('a.ipynb', { current: { focus } })
  vi.advanceTimersByTime(100)
  expect(focus).toHaveBeenCalledTimes(1)
  stop()
  // A tab that comes back was not asked for again.
  takeFocus('a.ipynb', { current: { focus } })()
  vi.advanceTimersByTime(100)
  expect(focus).toHaveBeenCalledTimes(1)
})

it('takes the focus of a file that is already drawn when it is asked for', () => {
  const stop = takeFocus('a.ipynb', { current: { focus } })
  vi.advanceTimersByTime(100)
  expect(focus).not.toHaveBeenCalled()
  focusFile('other.ipynb')
  vi.advanceTimersByTime(100)
  expect(focus).not.toHaveBeenCalled()
  focusFile('a.ipynb')
  vi.advanceTimersByTime(100)
  expect(focus).toHaveBeenCalledTimes(1)
  stop()
})

it('leaves the focus with a person who typed after asking, and with an old ask', () => {
  focusFile('a.ipynb')
  keys.dispatchEvent(new Event('input'))
  takeFocus('a.ipynb', { current: { focus } })
  vi.advanceTimersByTime(100)
  useCursor.setState({ path: 'b.ipynb', asked: performance.now() - 6_000 })
  takeFocus('b.ipynb', { current: { focus } })
  vi.advanceTimersByTime(100)
  expect(focus).not.toHaveBeenCalled()
})
