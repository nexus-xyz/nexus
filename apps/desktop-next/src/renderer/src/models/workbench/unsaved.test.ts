import { beforeEach, expect, test, vi } from 'vitest'

const disk = new Map<string, string>()
vi.stubGlobal('localStorage', {
  getItem: (key: string) => disk.get(key) ?? null,
  setItem: (key: string, value: string) => void disk.set(key, value),
})
vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({}) }))

const { closeFile, filesView, openFile, recallDrafts, setDraft, unsavedCount, useFilesViews } = await import('./files')
const { flushKept } = await import('../kept')
const { AGAIN_AFTER } = await import('@/lib/again')

const draft = { text: 'mine', base: 'old', baseSha256: 'a' }
/** The window is gone and there again: memory is new, the device's storage is not. */
const reload = () => useFilesViews.setState({}, true)

/** Past the moment in which a second press does not count. */
const later = () => vi.advanceTimersByTime(AGAIN_AFTER)

beforeEach(() => {
  vi.useFakeTimers()
  disk.clear()
  reload()
})

test('unsaved words are there again after a reload, until they are saved', () => {
  setDraft('s', 'a.ts', draft)
  flushKept()
  reload()
  recallDrafts('s')
  expect(filesView('s').drafts['a.ts']).toEqual(draft)
  expect(filesView('s')).toMatchObject({ path: 'a.ts', tabs: [{ path: 'a.ts', pinned: true }] })
  expect(unsavedCount()).toBe(1)

  setDraft('s', 'a.ts', undefined)
  flushKept()
  reload()
  recallDrafts('s')
  expect(unsavedCount()).toBe(0)
})

test('words the person discards do not come back', () => {
  setDraft('s', 'a.ts', draft)
  closeFile('s', 'a.ts')
  later()
  closeFile('s', 'a.ts')
  reload()
  recallDrafts('s')
  expect(unsavedCount()).toBe(0)
})

test('words typed after "close again to discard" are warned about again', () => {
  setDraft('s', 'a.ts', draft)
  closeFile('s', 'a.ts')
  setDraft('s', 'a.ts', { ...draft, text: 'more' })
  closeFile('s', 'a.ts')
  expect(filesView('s').drafts['a.ts']?.text).toBe('more')
  later()
  closeFile('s', 'a.ts')
  expect(filesView('s').drafts['a.ts']).toBeUndefined()
})

test('the second click of a double click on × discards nothing', () => {
  openFile('s', 'a.ts')
  setDraft('s', 'a.ts', draft)
  closeFile('s', 'a.ts')
  vi.advanceTimersByTime(120)
  closeFile('s', 'a.ts')
  expect(filesView('s').drafts['a.ts']).toEqual(draft)
  expect(filesView('s').tabs).toHaveLength(1)
})
