import { beforeEach, expect, it, vi } from 'vitest'
import type { Note, SharedMemoryChanged } from '@shared/nexus-kit/protocol/types'

const ask = vi.hoisted(() => vi.fn())
vi.mock('./change', () => ({ ask }))
import { clearNotes, deleteNotes, factsOf, placeNotes, pushed } from './sharedNotes'

const note = (id: string, savedAt: string, more: Partial<Note> = {}): Note => ({ id, version: `${id}-1`, preview: id, place: { kind: 'everywhere' }, savedBy: 'person', savedAt, ...more })
const push = (more: Partial<SharedMemoryChanged>): SharedMemoryChanged => ({ reset: false, more: false, on: true, unreadable: 0, notes: [], removed: [], ...more })
const none = { on: false, notes: [], unreadable: 0, loaded: false }
const refused = (code: string, nexus: object = {}) => Object.assign(new Error('no'), { error: { code, nexus } })
const [a, b, c] = [note('a', '2026-12-03T10:00:00Z'), note('b', '2026-12-02T10:00:00Z'), note('c', '2026-12-01T10:00:00Z')]

beforeEach(() => ask.mockReset())

it('has all notes once every page came, the newest first', () => {
  const first = pushed(none, push({ reset: true, more: true, notes: [a, b] }))
  expect(first.loaded).toBe(false)
  const all = pushed(first, push({ notes: [c] }))
  expect([all.loaded, all.notes.map(({ id }) => id)]).toEqual([true, ['a', 'b', 'c']])
})

it('takes a change in place, and keeps the list while more of it comes', () => {
  const was = { on: true, notes: [a, b, c], unreadable: 0, loaded: true }
  const now = pushed(was, push({ more: true, notes: [{ ...b, version: 'b-2' }], removed: ['c'], unreadable: 1 }))
  expect([now.loaded, now.unreadable, now.notes.map(({ version }) => version)]).toEqual([true, 1, ['a-1', 'b-2']])
})

it('forgets the notes when it is turned off', () => {
  expect(pushed({ on: true, notes: [a], unreadable: 0, loaded: true }, push({ reset: true, on: false }))).toEqual({ ...none, loaded: true })
})

it('says where a note is used, who saved it and when', () => {
  expect(factsOf(a)).toMatch(/^All projects · You · .*2026/)
  expect(factsOf({ ...a, place: { kind: 'repository', repository: 'remote:x' }, placeName: 'acme/website', savedBy: 'import', agent: 'codex' })).toMatch(/^acme\/website · Imported from Codex · /)
})

it('leaves a note that changed meanwhile, and moves the others', async () => {
  ask.mockResolvedValueOnce({}).mockRejectedValueOnce(refused('note_changed', { current: { note: b, text: 'b' } })).mockRejectedValueOnce(refused('note_not_found'))
  expect(await placeNotes('move', [a, b, c], { kind: 'everywhere' })).toEqual({ done: 1, left: 2 })
  expect(ask.mock.calls[0]![2]).toEqual({ note: 'a', version: 'a-1', change: { kind: 'move', place: { kind: 'everywhere' } } })
})

it('says how far it came when the rest cannot be moved', async () => {
  ask.mockResolvedValueOnce({}).mockRejectedValueOnce(refused('shared_memory_off'))
  await expect(placeNotes('copy', [a, b], { kind: 'everywhere' })).rejects.toThrow('1 note copied, then it stopped: no')
  ask.mockRejectedValueOnce(refused('shared_memory_off'))
  await expect(placeNotes('copy', [a], { kind: 'everywhere' })).rejects.toThrow(/^no$/)
})

it('deletes what the person saw, and says that nothing went when it changed', async () => {
  ask.mockResolvedValueOnce({})
  await deleteNotes([a])
  expect(ask).toHaveBeenCalledWith('local', 'deleteNotes', { notes: [{ note: 'a', version: 'a-1' }] })
  ask.mockRejectedValueOnce(refused('note_changed', { changed: [a, b] }))
  await expect(deleteNotes([a, b, c])).rejects.toThrow('Nothing was deleted. 2 notes have changed')
  ask.mockRejectedValueOnce(refused('confirmation_required', { notes: 4 }))
  await expect(clearNotes(3)).rejects.toThrow('Nothing was deleted. There are 4 notes now.')
})
