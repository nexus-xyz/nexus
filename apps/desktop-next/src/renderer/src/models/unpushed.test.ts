import { expect, it } from 'vitest'
import type { SessionGit } from '@shared/nexus-kit/protocol/types'
import { workIn } from './unpushed'

const track = (ahead: number) => ({ name: 'origin/x', ahead, behind: 0 })
const git = (more: Partial<SessionGit>): SessionGit => ({ repository: true, uncommitted: { files: 0, added: 0, removed: 0 }, ...more }) as SessionGit

it('knows work that only the machine has', () => {
  expect(workIn(git({ upstream: track(0) }))).toBe('pushed')
  expect(workIn(git({ upstream: track(2) }))).toBe('unpushed')
  expect(workIn(git({ upstream: track(0), uncommitted: { files: 1, added: 1, removed: 0 } }))).toBe('uncommitted')
  // Never pushed.
  expect(workIn(git({ base: track(1) }))).toBe('unpushed')
  expect(workIn(git({ base: track(0) }))).toBe('pushed')
  // A branch that was never pushed: the machine answered, so it is not said that it did not.
  expect(workIn(git({}))).toBe('unknown')
  expect(workIn({ repository: false, repositories: [{}] } as SessionGit)).toBe('unknown')
  expect(workIn({ repository: false, repositories: [{ uncommitted: { files: 2 } }] } as SessionGit)).toBe('uncommitted')
})
