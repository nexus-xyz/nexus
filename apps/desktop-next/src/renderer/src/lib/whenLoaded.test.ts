import { afterEach, expect, it, vi } from 'vitest'
import { whenLoaded } from './whenLoaded'

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('loads a part that did not come offline once the page is back, and starts it once', async () => {
  vi.useFakeTimers()
  const page = new EventTarget()
  vi.stubGlobal('window', page)
  const started: string[] = []
  // Three tries each time that there is a network.
  let tries = 0
  const load = () => (++tries <= 6 ? Promise.reject(new Error('offline')) : Promise.resolve('the part'))
  const online = async () => (page.dispatchEvent(new Event('online')), await vi.advanceTimersByTimeAsync(2_000))
  whenLoaded(load, (part) => started.push(part))
  await vi.advanceTimersByTimeAsync(2_000)
  expect(started).toEqual([])
  await online()
  expect(tries).toBe(6)
  await online()
  await online()
  expect(started).toEqual(['the part'])
  expect(tries).toBe(7)
})
