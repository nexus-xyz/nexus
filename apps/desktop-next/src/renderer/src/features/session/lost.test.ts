import { beforeEach, expect, it, vi } from 'vitest'
import type { Lost } from '@/models/sessions'

let waiting: Lost[] = []
const did: string[] = []
const send = vi.fn(async (_session: string, text: string) => (did.push(`send ${text}`), 'sent' as string))
vi.mock('@/models/sessions', () => ({
  lostNow: () => waiting,
  settleLost: (_session: string, seq: number) => (did.push(`settle ${seq}`), (waiting = waiting.filter((one) => one.seq !== seq))),
  trySend: send,
}))
const notify = vi.fn()
vi.mock('@/models/notices', () => ({ notify }))
const addToDraft = vi.fn()
vi.mock('@/models/drafts', () => ({ addToDraft }))
vi.mock('@/features/composer', () => ({ addFiles: vi.fn() }))
const files = vi.fn(async (): Promise<unknown[] | undefined> => [])
vi.mock('./again', () => ({ LOST: 'not here', filesAgain: files, picturesOf: () => [] }))

const { editLost, sendFirstThenLost, sendLost } = await import('./lost')
const one = (seq: number, text: string): Lost => ({ seq, text, images: [] })

beforeEach(() => {
  vi.clearAllMocks()
  did.length = 0
  waiting = [one(3, 'first'), one(5, 'second')]
})

it('sends what waited once each, in order, also when Resume is pressed twice', async () => {
  await Promise.all([sendLost('s'), sendLost('s')])
  expect(did).toEqual(['send first', 'settle 3', 'send second', 'settle 5'])
})

it('keeps the ones after a message that did not go', async () => {
  send.mockResolvedValueOnce('refused')
  await sendLost('s')
  expect(waiting.map(({ text }) => text)).toEqual(['second'])
})

it('keeps a message whose files are not here, and says so', async () => {
  files.mockResolvedValueOnce(undefined)
  await sendLost('s')
  expect(send).not.toHaveBeenCalled()
  expect(waiting).toHaveLength(2)
  files.mockRejectedValueOnce(new Error('offline'))
  await sendLost('s')
  expect(waiting).toHaveLength(2)
  expect(notify).toHaveBeenCalledTimes(2)
})

it('a new message goes first, and what waited follows it', async () => {
  sendFirstThenLost('s', 'new')
  await vi.waitFor(() => expect(waiting).toEqual([]))
  expect(did.filter((what) => what.startsWith('send'))).toEqual(['send new', 'send first', 'send second'])
})

it('nothing follows a new message that did not go', async () => {
  send.mockResolvedValueOnce('failed')
  sendFirstThenLost('s', 'new')
  await new Promise((done) => setTimeout(done))
  expect(waiting).toHaveLength(2)
})

it('Edit puts its words in the message box, and it waits no more', () => {
  editLost('s', waiting[0]!)
  expect(addToDraft).toHaveBeenCalledWith('s', 'first')
  expect(waiting.map(({ seq }) => seq)).toEqual([5])
})
