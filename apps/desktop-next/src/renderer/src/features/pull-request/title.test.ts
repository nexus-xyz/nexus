import { expect, test } from 'vitest'
import type { SessionGit } from '@shared/nexus-kit/protocol/types'
import { titleFor } from './title'

const git = (ahead: number | undefined) => ({ repository: true, branch: 'nexus/bread', base: ahead === undefined ? undefined : { name: 'origin/main', ahead, behind: 0 }, commits: [{ subject: 'Open the bakery' }] }) as unknown as SessionGit

test('a pull request is named after the branch, and never after a commit of the branch it goes into', () => {
  expect(titleFor(git(1), 'Bake bread')).toBe('Open the bakery')
  expect(titleFor(git(0), 'Bake bread')).toBe('Bake bread')
  expect(titleFor(git(0), undefined)).toBe('')
  // An engine that does not count says nothing: then its newest commit is the best guess.
  expect(titleFor(git(undefined), 'Bake bread')).toBe('Open the bakery')
})
