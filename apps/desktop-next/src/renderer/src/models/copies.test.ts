import { expect, test } from 'vitest'
import { localStart } from './copies'

const folders = ['one', 'two'].map((id) => ({ id, name: id, server: 'local' as const }))
test('a single joined folder starts immediately, several need one decision', () => {
  const one = folders.slice(0, 1)
  expect(localStart(one, undefined, 'local', false).folder).toBe(one[0])
  expect(localStart(one, 'gone', 'local', false).folder).toBe(one[0])
  expect(localStart(one, undefined, 'local', false, false).ask).toBe(true)
  expect(localStart(folders, undefined, 'local', false).ask).toBe(true)
  expect(localStart(folders, 'two', 'local', false).folder).toBe(folders[1])
  expect(localStart(folders, 'gone', 'local', false).ask).toBe(true)
})
test('a cloud start never sends a folder id, and offline can still use the chosen folder', () => {
  expect(localStart(folders, 'two', 'cloud', false).folder).toBeUndefined()
  expect(localStart(folders, 'two', 'cloud', true).folder).toBe(folders[1])
})
