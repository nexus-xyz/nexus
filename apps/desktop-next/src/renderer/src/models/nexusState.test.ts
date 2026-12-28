import { expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { nexusStatus } from './nexusState'

const row = (more: Partial<SessionRow>) => ({ id: 's', state: 'idle', busy: false, openPrompts: 0, updatedAt: '2026-12-21T10:00:00Z', ...more }) as SessionRow

it('says what asks the most of its sessions, and first of all that it is paused', () => {
  const works = row({ busy: true })
  const asks = row({ openPrompts: 1 })
  expect(nexusStatus([], undefined)).toBe('idle')
  expect(nexusStatus([row({}), works], false)).toBe('running')
  expect(nexusStatus([works, asks], false)).toBe('you')
  expect(nexusStatus([works, asks], true)).toBe('paused')
  // One that is put away asks for nothing.
  expect(nexusStatus([row({ openPrompts: 1, archived: true })], false)).toBe('idle')
})
