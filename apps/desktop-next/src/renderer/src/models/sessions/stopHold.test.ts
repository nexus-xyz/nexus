import { beforeEach, expect, it, vi } from 'vitest'

const sent = vi.hoisted(() => [] as unknown[])
const known = vi.hoisted(() => ({ server: 'local', features: [] as string[] }))
vi.mock('@/services/core', () => ({ core: () => ({ hello: () => known }) }))
vi.mock('../change', () => ({ ask: vi.fn(), inSession: (_session: string, _name: string, args: unknown) => (sent.push(args), Promise.resolve({})) }))
vi.mock('./lists', () => ({ knownSession: () => known }))
vi.mock('./live', () => ({ liveNow: () => undefined }))

const { goOn, heldByPerson, holdAgain, isNoted, isTheirs } = await import('./stopHold')
const waits = (turn: string, held = false) => ({ turn, held })

beforeEach(() => {
  sent.length = 0
  known.server = 'local'
  known.features = []
  heldByPerson('s', 'mine', true)
})

it('holds a message of the person again once the engine let it go, and once only', async () => {
  holdAgain('s', [waits('other'), waits('mine')])
  holdAgain('s', [waits('mine')])
  expect(sent).toEqual([{ message: 'mine', change: { kind: 'hold', held: true } }])
  await new Promise((done) => setTimeout(done))
  holdAgain('s', [waits('mine', true)])
  expect(sent).toHaveLength(1)
})
it('leaves one that the person let go, and those of the cloud', () => {
  known.server = 'cloud'
  holdAgain('s', [waits('mine')])
  known.server = 'local'
  heldByPerson('s', 'mine', false)
  holdAgain('s', [waits('mine')])
  expect(sent).toEqual([])
})

it('tells a newer engine once whose hold it was, and forgets its own note', async () => {
  known.features = ['queueHeldBy']
  holdAgain('s', [{ ...waits('mine', true), heldBy: 'engine' }])
  expect(sent).toEqual([{ message: 'mine', change: { kind: 'hold', held: true } }])
  await new Promise((done) => setTimeout(done))
  expect(isNoted('s', 'mine')).toBe(false)
  heldByPerson('s', 'mine', true)
  holdAgain('s', [{ ...waits('mine', true), heldBy: 'person' }])
  expect([sent.length, isNoted('s', 'mine')]).toEqual([1, false])
})
it('knows by the server who paused a message', () => {
  heldByPerson('s', 'mine', false)
  const by = (heldBy?: string) => isTheirs('s', { ...waits('mine', true), heldBy })
  expect([by('person'), by('somebody'), by('engine'), by()]).toEqual([true, true, false, false])
})
it('lets nothing go itself where the server does', () => {
  known.features = ['queueHeldBy']
  goOn('s', 'first')
  expect(sent).toEqual([])
})
