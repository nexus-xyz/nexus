import { expect, test, vi } from 'vitest'
import { filesView, saveDraft, setDraft } from './files'

const write = vi.hoisted(() => ({ answer: () => {} }))
vi.mock('../change', () => ({ inSession: () => new Promise((done) => (write.answer = () => done({ sha256: 'new', size: 5 }))) }))
vi.mock('./server', () => ({
  limit: (_: string, __: string, most: number) => most,
  offers: () => true,
  serverOf: () => 'local',
}))
vi.mock('@/services/core', () => ({ newKey: () => 'k' }))

test('what is typed while the file saves stays unsaved, on top of what was saved', async () => {
  setDraft('s', 'a.txt', { text: 'FIRST', base: '', baseSha256: 'old' })
  const saving = saveDraft('s', 'a.txt')
  setDraft('s', 'a.txt', { text: 'FIRST more', base: '', baseSha256: 'old' })
  write.answer()
  await saving
  expect(filesView('s').drafts['a.txt']).toEqual({ text: 'FIRST more', base: 'FIRST', baseSha256: 'new' })

  const again = saveDraft('s', 'a.txt')
  write.answer()
  await again
  expect(filesView('s').drafts['a.txt']).toBeUndefined()
})
