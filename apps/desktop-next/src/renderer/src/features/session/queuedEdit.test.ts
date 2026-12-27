import { beforeEach, describe, expect, it, vi } from 'vitest'

const seen = vi.hoisted(() => ({ queue: [{ turn: 't' }] as { turn: string }[], change: vi.fn(async (..._args: unknown[]) => true), draft: vi.fn(), keep: vi.fn(), drop: vi.fn(), says: false, rows: [] as { kind: string; key: string; status: string }[] }))
vi.mock('@/models/sessions', () => ({ changeQueued: seen.change, editingNow: new Set(), saysHolder: () => seen.says, liveNow: () => ({ queue: seen.queue, rows: seen.rows }) }))
vi.mock('@/models/drafts', () => ({ addToDraft: seen.draft }))
vi.mock('@/models/edits', () => ({ keepEdit: seen.keep, dropEdit: seen.drop }))
vi.mock('@/models/notices', () => ({ notify: vi.fn() }))

const { resetScope } = await import('@/models/scope')
const { editQueued } = await import('./queuedEdit')
const changes = () => seen.change.mock.calls.map((call) => call[2])

beforeEach(() => {
  vi.clearAllMocks()
  seen.says = false
  seen.queue = [{ turn: 't' }]
  seen.rows = [{ kind: 'end', key: 'end:1', status: 'interrupted' }]
})

describe('changing a queued message', () => {
  it('holds it until the new words are in', async () => {
    const edit = editQueued('s', 't', { text: 'old', held: false })
    expect(changes()).toEqual([{ kind: 'hold', held: true }])
    await edit.end('new')
    expect(changes().slice(1)).toEqual([{ kind: 'edit', text: 'new' }, { kind: 'hold', held: false }])
  })

  it('gives the new words back when the change is refused', async () => {
    const edit = editQueued('s', 't', { text: 'old', held: true })
    seen.change.mockResolvedValueOnce(false)
    await edit.end('new')
    expect(seen.draft).toHaveBeenCalledWith('s', 'new')
  })

  it('leaves a message on hold that was on hold', async () => {
    await editQueued('s', 't', { text: 'old', held: true }).end()
    expect(changes()).toEqual([])
  })

  it('keeps the words when the message was sent all the same', async () => {
    const edit = editQueued('s', 't', { text: 'old', held: false })
    seen.queue = []
    await edit.end('new')
    expect(seen.draft).toHaveBeenCalledWith('s', 'new')
  })

  it('never sends a message that was only edited: a Stop during the edit keeps it held', async () => {
    const edit = editQueued('s', 't', { text: 'old', held: false })
    seen.rows = [...seen.rows, { kind: 'end', key: 'end:2', status: 'interrupted' }]
    await edit.end('new')
    expect(changes().slice(1)).toEqual([{ kind: 'edit', text: 'new' }])
  })

  it('takes what a newer server keeps for the time of the edit, and gives it back', async () => {
    seen.says = true
    const edit = editQueued('s', 't', { text: 'old', held: true, theirs: false })
    expect(changes()).toEqual([{ kind: 'hold', held: true }])
    // Also after a Stop meanwhile: the server knows that it waits, and Resume takes it along.
    seen.rows = [...seen.rows, { kind: 'end', key: 'end:2', status: 'interrupted' }]
    await edit.end('new')
    expect(changes().slice(1)).toEqual([{ kind: 'edit', text: 'new' }, { kind: 'hold', held: false }])
  })

  it('lets nothing go when the server did not take the hold', async () => {
    seen.says = true
    seen.change.mockResolvedValueOnce(false)
    await editQueued('s', 't', { text: 'old', held: true, theirs: false }).end()
    expect(changes()).toEqual([{ kind: 'hold', held: true }])
  })

  it('leaves paused what the person paused, also with new words', async () => {
    seen.says = true
    await editQueued('s', 't', { text: 'old', held: true, theirs: true }).end()
    expect(changes()).toEqual([])
    await editQueued('s', 't', { text: 'old', held: true, theirs: true }).end('new')
    expect(changes()).toEqual([{ kind: 'edit', text: 'new' }, { kind: 'hold', held: true }])
  })

  it('keeps what is typed until it is saved, and gives none of it to the next person', async () => {
    const edit = editQueued('s', 't', { text: 'old', held: true })
    edit.typed('better')
    expect(seen.keep).toHaveBeenCalledWith('t', 's', 'better')
    resetScope()
    seen.queue = []
    await edit.end('better')
    expect([seen.drop.mock.calls, seen.draft.mock.calls]).toEqual([[], []])
  })
})
