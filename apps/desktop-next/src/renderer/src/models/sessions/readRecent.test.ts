import { expect, it, vi } from 'vitest'

const app = vi.hoisted(() => ({ status: 'signed-out', asked: [] as string[], reset: (_first: boolean) => {} }))
vi.mock('../account', () => ({ useAccount: { getState: () => ({ auth: { status: app.status } }) } }))
vi.mock('../scope', () => ({ onScopeReset: (reset: (first: boolean) => void) => void (app.reset = reset) }))
vi.mock('../navigation', () => ({ useNavigation: { getState: () => ({ route: { name: 'home' } }) } }))
vi.mock('./lists', () => ({ knownSession: (id: string) => ({ server: id.startsWith('cs_') ? 'cloud' : 'local' }), useLists: { subscribe: () => () => {}, getState: () => ({ loaded: { cloud: false }, sessions: new Map() }) } }))
vi.mock('./live', () => ({ readFirst: (session: string) => app.asked.push(session), readTail: (session: string) => (app.asked.push(session), Promise.resolve()) }))

const { startReadingFirst } = await import('./readRecent')
const { readLikely } = await import('./readLikely')

it('reads the session of the address only when a page that just loaded has somebody signed in', () => {
  startReadingFirst(() => 'cs_1')
  // Nobody signed in, and a sign-out while the address still names it.
  app.reset(true)
  app.reset(false)
  expect(app.asked).toEqual([])
  app.status = 'signed-in'
  app.reset(true)
  expect(app.asked).toEqual(['cs_1'])
})

it('reads the rows that stay on the screen of a touch screen', async () => {
  vi.useFakeTimers()
  let rows: string[] = []
  const covered = new Set(['cs_under'])
  const row = (id: string) => ({ dataset: { session: id }, getBoundingClientRect: () => ({ left: 0, top: rows.indexOf(id), width: 0, height: 0 }), contains: (at: string) => at === id && !covered.has(id) })
  vi.stubGlobal('window', { matchMedia: () => ({ matches: true }) })
  vi.stubGlobal('document', { hidden: false, querySelectorAll: () => rows.map(row), elementFromPoint: (_: number, y: number) => rows[y] })
  app.status = 'signed-in'
  app.asked.length = 0
  readLikely()
  rows = ['cs_stays', 'cs_passes', 'cs_under', 'local_1']
  await vi.advanceTimersByTimeAsync(700)
  expect(app.asked).toEqual([])
  rows = ['cs_stays', 'cs_under', 'local_1']
  await vi.advanceTimersByTimeAsync(700)
  expect(app.asked).toEqual(['cs_stays'])
  vi.useRealTimers()
  vi.unstubAllGlobals()
})
