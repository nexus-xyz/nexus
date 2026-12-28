import { expect, test } from 'vitest'
import { NONE } from '@/features/home'
import { FOLDER, firstPick } from './pick'

const projects = [{ id: 'web' }, { id: 'api' }]
const repos = [{ key: 'github:1', name: 'acme/web' }, { key: 'github:2', name: 'Acme/Docs' }]

test('the step opens with the project that New session would open with', () => {
  expect(firstPick(projects, repos, '', true, true)).toBe('web')
  expect(firstPick(projects, repos, 'api', true, true)).toBe('api')
  expect(firstPick(projects, repos, 'gone', true, true)).toBe('web')
  expect(firstPick(projects, repos, NONE, true, true)).toBe(NONE)
})
test('with no project it is a repository that can start, else a folder', () => {
  expect(firstPick([], repos, '', true, true)).toBe('repo:github:1')
  expect(firstPick([], repos, '', true, false)).toBe(FOLDER)
  expect(firstPick([], [], '', true, true)).toBe(FOLDER)
  expect(firstPick([], [], '', false, true)).toBe(NONE)
})
