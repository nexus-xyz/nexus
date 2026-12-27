import { beforeEach, expect, test, vi } from 'vitest'
import type { Sent } from './earlyStop'

const fake = vi.hoisted(() => ({ features: { cloud: ['startNotes'], local: ['sharedMemory'] } as Record<string, string[]>, read: (): Promise<unknown> => Promise.resolve({ notes: [] }), starts: [] as Record<string, unknown>[], no: undefined as Error | undefined }))
vi.mock('@/services/core', () => ({
  newKey: () => `k${fake.starts.length}`,
  core: (server: string) => ({
    hello: () => ({ features: fake.features[server] }),
    statusChanges: () => () => {},
    request: (name: string, args: Record<string, unknown>) => {
      if (name === 'readNotesForCloud') return fake.read()
      fake.starts.push(args)
      const { no } = fake
      if (args.notes) fake.no = undefined
      return no ? Promise.reject(no) : Promise.resolve({ row: { id: 'cs_1' }, start: {} })
    },
  }),
}))
vi.mock('@/services/platform', () => ({ call: vi.fn(), platform: () => ({ has: { localEngine: true } }) }))
vi.mock('../agents', () => ({ accountPicked: async () => {}, namesAccounts: () => true }))
vi.mock('./lists', () => ({ knownSession: () => undefined, showNamed: () => {}, takeRow: () => {}, useLists: { subscribe: () => () => {} } }))
vi.mock('./ranOn', () => ({ startedOn: () => {} }))

const { createSession } = await import('./create')
const notes = { notes: [{ id: 'n1', text: 'A secret habit' }], leftOut: 2 }
const start = async (repository?: string) => {
  const told: Sent[] = []
  await createSession('cloud', { project: 'pr', text: 'go' }, undefined, (sent) => told.push(sent), undefined, repository)
  return told
}
const web = 'https://github.com/acme/web'

beforeEach(() => {
  fake.starts = []
  fake.no = undefined
  fake.features = { cloud: ['startNotes'], local: ['sharedMemory'] }
  fake.read = () => Promise.resolve(notes)
})

test('the answer goes along unchanged, and what is kept of the start has only the repository', async () => {
  const told = await start(web)
  expect(fake.starts).toMatchObject([{ text: 'go', notes }])
  expect(told).toMatchObject([{ by: 'core', notes: web }])
  expect(JSON.stringify(told)).not.toContain('habit')
})

test('nothing goes that New session did not say, nor to a server that does not take it', async () => {
  await start()
  fake.features.cloud = []
  await start(web)
  expect(fake.starts.map((one) => 'notes' in one)).toEqual([false, false])
})

test('notes never stop a start: not one that does not read, not one that takes too long, not one that is refused', async () => {
  fake.read = () => Promise.reject(new Error('No.'))
  await start(web)
  vi.useFakeTimers()
  fake.read = () => new Promise(() => {})
  const slow = start(web)
  await vi.advanceTimersByTimeAsync(3_000)
  await slow
  vi.useRealTimers()
  expect(fake.starts.map((one) => 'notes' in one)).toEqual([false, false])
  fake.starts = []
  fake.read = () => Promise.resolve(notes)
  fake.no = Object.assign(new Error('Too many.'), { error: { type: 'invalid_request_error', param: 'notes' } })
  await start(web)
  expect(fake.starts.map((one) => 'notes' in one)).toEqual([true, false])
})
