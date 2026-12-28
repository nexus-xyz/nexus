import { expect, test } from 'vitest'
import { localStart } from './copies'

const folders = ['one', 'two'].map((id) => ({ id, name: id, server: 'local' as const }))
test('a local start asks even for one folder until a choice is saved', () => {
  expect(localStart(folders.slice(0, 1), undefined, 'local', false).ask).toBe(true)
  expect(localStart(folders, 'two', 'local', false).folder).toBe(folders[1])
  expect(localStart(folders, 'gone', 'local', false).ask).toBe(true)
})
test('a cloud start never sends a folder id, and offline can still use the chosen folder', () => {
  expect(localStart(folders, 'two', 'cloud', false).folder).toBeUndefined()
  expect(localStart(folders, 'two', 'cloud', true).folder).toBe(folders[1])
})
