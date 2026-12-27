import { beforeEach, describe, expect, it, vi } from 'vitest'

const calls: string[] = []
let turn: object | undefined
let stops = true
let takes: boolean | 'no rewind' = true
vi.mock('@/features/composer', () => ({
  notUploaded: () => {},
  addFiles: async () => {},
  clearFiles: () => calls.push('clear'),
  upload: async () => {
    if (!takes) throw new Error('no')
    calls.push('upload')
    return { files: [{ uploaded: { id: 'a1' } }], ids: ['a1'], sent: () => {} }
  },
  giveFiles: () => {},
}))
vi.mock('@/models/sessions', () => ({
  knownSession: () => ({ server: 'local', row: {} }),
  liveNow: () => ({ turn }),
  keepLive: () => () => {},
  stopTurn: () => {
    calls.push('stop')
    if (stops) setTimeout(() => (turn = undefined), 300)
  },
  replaceMessage: async (_: string, seq: number, text: string, files?: { uploaded: { id: string } }[]) => (calls.push(`replace ${seq} ${text} ${files?.map(({ uploaded }) => uploaded.id).join()}`), takes !== 'no rewind'),
}))
vi.mock('@/models/notices', () => ({ notify: () => {} }))

const { changeEdit, endEdit, sendEdit, startEdit, useEditing } = await import('./editing')

beforeEach(async () => {
  takes = true
  stops = true
  turn = undefined
  await startEdit('s', { seq: 3, text: 'old\n\nAttached files (on this session\'s computer):\n- "a.csv": "/x/a.csv"', images: [] })
  calls.length = 0
})

it('cuts only after the files are up, and keeps the file note', async () => {
  changeEdit('s', { text: 'new' })
  await sendEdit('s')
  expect(calls).toEqual(['upload', 'replace 3 new\n\nAttached files (on this session\'s computer):\n- "a.csv": "/x/a.csv" a1', 'clear'])
  expect(useEditing.getState().s).toBeUndefined()
})

it('takes nothing away when the upload fails', async () => {
  takes = false
  await sendEdit('s')
  expect(calls).toEqual([])
  expect(useEditing.getState().s?.failed).toBe(true)
})

it('stays open when the session cannot go back', async () => {
  takes = 'no rewind'
  await sendEdit('s')
  expect(useEditing.getState().s?.failed).toBe(true)
})

describe('while the agent works', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    turn = {}
    changeEdit('s', { text: 'new' })
    return () => vi.useRealTimers()
  })

  it('stops it, then sends', async () => {
    const sent = sendEdit('s')
    expect(useEditing.getState().s?.stopping).toBe(true)
    void sendEdit('s')
    await vi.advanceTimersByTimeAsync(500)
    await sent
    expect(calls.map((one) => one.split(' ')[0])).toEqual(['stop', 'upload', 'replace', 'clear'])
  })

  it('replaces nothing when it does not stop, and says so', async () => {
    stops = false
    const sent = sendEdit('s')
    await vi.advanceTimersByTimeAsync(21_000)
    await sent
    expect(calls).toEqual(['stop'])
    expect(useEditing.getState().s).toMatchObject({ text: 'new', stopping: false, unstopped: true })
  })

  it('sends nothing after Cancel', async () => {
    const sent = sendEdit('s')
    endEdit('s')
    await vi.advanceTimersByTimeAsync(500)
    await sent
    expect(calls).toEqual(['stop', 'clear'])
  })
})
