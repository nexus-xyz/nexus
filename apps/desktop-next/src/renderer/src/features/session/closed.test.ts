import { expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { hasEnded } from '@/models/sessions/over'
import { canGoBack, whyClosed } from './closed'

const row = (more: object = {}) => ({ where: { kind: 'local' }, archived: false, ...more }) as unknown as SessionRow

it('goes back only in a session that is open and at rest', () => {
  expect(canGoBack(row(), false, false)).toBe(true)
  expect(canGoBack(row(), false, true)).toBe(false)
  expect(canGoBack({ ...row(), agent: 'nexus' }, false, false)).toBe(false)
  expect(canGoBack(row({ background: { waits: false, running: 1 } }), false, false)).toBe(false)
  expect(canGoBack(row({ archived: true }), false, false)).toBe(false)
  expect(canGoBack(row({ where: { kind: 'local', online: false } }), false, false)).toBe(false)
  expect(canGoBack(row(), true, false)).toBe(false)
  expect(canGoBack(undefined, false, false)).toBe(false)
})

it('says why a session is closed', () => {
  expect(whyClosed(row({ archived: true, where: { kind: 'cloud', online: false } }), false)).toBe('away')
  expect(whyClosed(row({ where: { kind: 'cloud' } }), true)).toBeUndefined()
})

it('a session on a personal plan is closed to every sign-in but its person’s', () => {
  expect(whyClosed(row(), false)).toBeUndefined()
  expect(whyClosed(row(), false, true)).toBe('person')
  // Restoring it would be refused too.
  expect(whyClosed({ ...row(), archived: true }, false, true)).toBe('person')
  expect(canGoBack(row(), false, false, true)).toBe(false)
})

it('one that can only be read is closed whatever else it is, and offers no way to restore it', () => {
  expect(whyClosed(row({ archived: true }), false, false, false, true)).toBe('reads')
  expect(canGoBack(row(), false, false, false, false, true)).toBe(false)
})

it('one whose plan was stopped takes no message, and goes back to nothing', () => {
  expect(whyClosed(row(), false, false, true)).toBe('stopped')
  expect(whyClosed(row({ archived: true }), false, false, true)).toBe('stopped')
  expect(canGoBack(row(), false, false, false, true)).toBe(false)
})

it('only a cloud session is over when it failed: one of this computer goes on with the next message', () => {
  expect([hasEnded('cloud', 'failed'), hasEnded('cloud', 'running'), hasEnded('local', 'failed'), hasEnded(undefined, undefined)]).toEqual([true, false, false, false])
})

it("one on the person's own agent only goes on, and is there to read once that agent is removed", () => {
  const own = row({ agent: 'acp', customAgent: { id: 'local-1', name: 'Hermes' } })
  expect(canGoBack(own, false, false)).toBe(false)
  expect(whyClosed(own, false)).toBeUndefined()
  expect(whyClosed(own, false, false, false, false, true)).toBe('removed')
})

it('one whose folder this app does not work in can be read, and an archived one is restored first', () => {
  const details = { worktree: { branch: 'fix', base: 'main', removed: true } }
  expect(whyClosed(row({ details }), false)).toBe('folder')
  expect(whyClosed(row({ details, archived: true }), false)).toBe('archived')
  expect(canGoBack(row({ details }), false, false)).toBe(false)
  expect(whyClosed(row({ details: { worktree: { branch: 'fix', base: 'main', borrowed: true } } }), false)).toBeUndefined()
})

it('one whose folder is gone says so, and one whose folder is there is open', () => {
  const at = (more: object) => whyClosed(row({ details: { worktree: { branch: 'fix', base: 'main', borrowed: true, ...more } } }), false)
  expect([at({}), at({ removed: false }), at({ removed: true })]).toEqual([undefined, undefined, 'gone'])
})

it('one that ended is over, archived or not, and its machine is not waited for', () => {
  const ended = (more: object = {}) => whyClosed(row({ where: { kind: 'cloud' }, state: 'failed', ...more }), false, false, false, false, false, true)
  expect(ended()).toBe('ended')
  expect(ended({ archived: true })).toBe('ended')
  expect(ended({ where: { kind: 'cloud', online: false } })).toBe('ended')
  expect(canGoBack(row({ where: { kind: 'cloud' } }), false, false, false, false, false, true)).toBe(false)
})
