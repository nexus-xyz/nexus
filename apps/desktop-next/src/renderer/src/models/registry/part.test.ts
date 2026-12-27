import { expect, test, vi } from 'vitest'
import { holdParts, idle, loadPart, part, preloadParts, sessionParts } from './part'

test('what a session shows loads first, and each other part waits until nothing else is to do', async () => {
  const waiting: (() => void)[] = []
  vi.stubGlobal('requestIdleCallback', (run: () => void) => waiting.push(run))
  const loaded: string[] = []
  const load = (name: string) => () => (loaded.push(name), Promise.resolve(() => null))
  part(load('settings'))
  part(load('usage'))
  part(load('session'), 'first')
  const done = preloadParts()
  await vi.waitFor(() => expect(waiting).toHaveLength(1))
  expect(loaded).toEqual(['session'])
  waiting[0]!()
  await vi.waitFor(() => expect(waiting).toHaveLength(2))
  expect(loaded).toEqual(['session', 'settings'])
  waiting[1]!()
  await done
  expect(loaded).toEqual(['session', 'settings', 'usage'])
  vi.unstubAllGlobals()
})

test('a session comes with what stands in it, also when one of them fails', async () => {
  const loaded: string[] = []
  part(() => (loaded.push('chip'), Promise.resolve(() => null)), 'session')
  part(() => Promise.reject(new Error('Gone.')), 'session')
  await sessionParts()
  expect(loaded).toEqual(['chip'])
})

test('while a session opens nothing else is idle, for some seconds at the most', async () => {
  vi.useFakeTimers()
  vi.stubGlobal('requestIdleCallback', (run: () => void) => setTimeout(run, 1))
  try {
    const [one, two] = [holdParts(), holdParts()]
    const done = vi.fn()
    void idle().then(done)
    one()
    one()
    await vi.advanceTimersByTimeAsync(500)
    expect(done).not.toHaveBeenCalled()
    two()
    await vi.advanceTimersByTimeAsync(5)
    expect(done).toHaveBeenCalled()
    holdParts()
    const later = vi.fn()
    void idle().then(later)
    await vi.advanceTimersByTimeAsync(2_900)
    expect(later).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(200)
    expect(later).toHaveBeenCalled()
  } finally {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

test('while the person types or clicks, nothing loads ahead', async () => {
  vi.useFakeTimers()
  const hands = new EventTarget()
  vi.stubGlobal('window', hands)
  vi.stubGlobal('requestIdleCallback', (run: () => void) => setTimeout(run, 1))
  try {
    const before = preloadParts()
    await vi.advanceTimersByTimeAsync(2_000)
    await before
    const load = vi.fn(() => Promise.resolve(() => null))
    part(load)
    hands.dispatchEvent(new Event('keydown'))
    const done = preloadParts()
    for (let key = 0; key < 10; key++) {
      await vi.advanceTimersByTimeAsync(300)
      hands.dispatchEvent(new Event('keydown'))
    }
    expect(load).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(420)
    expect(load).toHaveBeenCalledOnce()
    await done
  } finally {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

test('a part whose way here broke once is asked for again, and one that is gone says so', async () => {
  vi.useFakeTimers()
  try {
    let asked = 0
    const flaky = part(() => (++asked < 3 ? Promise.reject(new Error('Failed to fetch')) : Promise.resolve(() => null)))
    const got = loadPart(flaky)
    await vi.advanceTimersByTimeAsync(2_000)
    await expect(got).resolves.toBeTypeOf('function')
    const gone = expect(loadPart(part(() => Promise.reject(new Error('Gone.'))))).rejects.toThrow('Gone.')
    await vi.advanceTimersByTimeAsync(2_000)
    await gone
  } finally {
    vi.useRealTimers()
  }
})

test('a page without a network asks for no part, and gets it once the network is back', async () => {
  const page = new EventTarget()
  const browser = { onLine: false }
  vi.stubGlobal('window', page)
  vi.stubGlobal('navigator', browser)
  vi.stubGlobal('location', { protocol: 'https:' })
  vi.stubGlobal('requestIdleCallback', (run: () => void) => setTimeout(run))
  try {
    const load = vi.fn(() => Promise.resolve(() => null))
    const one = part(load, 'session')
    // A session opens without it.
    await sessionParts()
    await expect(loadPart(one)).rejects.toThrow('No network.')
    const ahead = preloadParts()
    await new Promise((done) => setTimeout(done, 20))
    // Chromium would never ask for it again.
    expect(load).not.toHaveBeenCalled()
    browser.onLine = true
    page.dispatchEvent(new Event('online'))
    await ahead
    expect(load).toHaveBeenCalledOnce()
    // The app on a computer has its files beside it.
    vi.stubGlobal('location', { protocol: 'app:' })
    browser.onLine = false
    await expect(loadPart(part(load))).resolves.toBeTypeOf('function')
  } finally {
    vi.unstubAllGlobals()
  }
})
