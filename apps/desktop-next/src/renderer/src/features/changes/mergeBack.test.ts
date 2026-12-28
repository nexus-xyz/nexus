import type { SessionGit, SessionRow } from '@shared/nexus-kit/protocol/types'
import { expect, test } from 'vitest'
import { hasWork } from '@/models/workbench/changes'
import { canMergeBack, mergeTarget } from './mergeBack'

const row = { id: 'cs_a', kind: 'code' } as SessionRow
const git = { repository: true, branch: 'nexus/fix', base: { name: 'origin/main', ahead: 1, behind: 0 } } as SessionGit

test('a branch goes back into the local one it was made from', () => {
  expect(mergeTarget(git)).toBe('main')
  expect(mergeTarget({ ...git, base: { ...git.base!, name: 'release/2' } })).toBe('release/2')
  expect(canMergeBack(row, git)).toBe(true)
})

test('only a session with a branch of its own has one to merge', () => {
  expect(canMergeBack(undefined, git)).toBe(false)
  expect(canMergeBack({ ...row, parent: 'cs_b' }, git)).toBe(false)
  expect(canMergeBack({ ...row, details: { review: { number: 1 } } as unknown as SessionRow['details'] }, git)).toBe(false)
  // The project's folder: the server names no branch it started from.
  expect(canMergeBack(row, { ...git, base: undefined })).toBe(false)
  expect(canMergeBack(row, { ...git, branch: 'main' })).toBe(false)
  expect(canMergeBack(row, { ...git, branch: undefined })).toBe(false)
})

test('with nothing left to merge there is nothing to ask', () => {
  const merged = { ...git, base: { ...git.base!, ahead: 0 } }
  expect(hasWork(git)).toBe(true)
  expect(hasWork(merged)).toBe(false)
  expect(hasWork({ ...merged, uncommitted: { files: 1 } } as SessionGit)).toBe(true)
})
