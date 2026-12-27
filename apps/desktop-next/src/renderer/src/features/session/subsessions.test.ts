import { expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { actionsOf, branchLine, compareHeader, crewOf, fanOutOf, mergeWords, startedOf, stateOf } from './subsessions'

const call = (output: string, more: object = {}) => ({ name: 'mcp__nexus_app__start_session', input: {} as Record<string, unknown>, state: 'done' as const, output, ...more })
const row = (id: string, more: Partial<SessionRow> = {}): SessionRow => ({ id, kind: 'code', title: id, state: 'running', busy: false, openPrompts: 0, queued: 0, where: { kind: 'local' }, archived: false, createdAt: '2026-12-21T07:00:00Z', updatedAt: '2026-12-21T07:01:00Z', ...more })
const details = (more: object) => ({ status: 'idle' as const, provider: 'nexus', costUsd: 0, ...more })

it('reads which session a start made, or why the cloud refused it', () => {
  expect(startedOf(call('Result:\n{"choice":"new","session_id":"cs_a"}'))).toEqual({ child: 'cs_a' })
  expect(startedOf(call('{"choice":"here"}'))).toBeUndefined()
  expect(startedOf(call('{"choice":"new","session_id":"cs_a"}', { name: 'handoff_session' }))).toBeUndefined()
  expect(startedOf(call('<tool_use_error>No seats</tool_use_error>', { state: 'failed', input: { location: 'cloud' } }))).toEqual({ refused: 'No seats' })
  expect(startedOf(call('No such agent', { state: 'failed' }))).toBeUndefined()
})

it('says where a subsession stands and what its card offers', () => {
  expect(stateOf(undefined)).toBe('running')
  expect(stateOf(row('a', { openPrompts: 1, busy: true }))).toBe('needs')
  expect(stateOf(row('a', { details: details({ status: 'interrupted' }) }))).toBe('stopped')
  const done = row('a', { details: details({ worktree: { branch: 'nexus/a', base: 'origin/main', changes: { files: 1, added: 2, removed: 0 } } }) })
  expect(actionsOf(stateOf(done), done)).toEqual(['merge', 'diff', 'pull', 'discard'])
  expect(branchLine(done, true)).toBe('nexus/a → main')
  expect(actionsOf('needs', done)).toEqual(['open'])
  expect(actionsOf('completed', row('b'))).toEqual(['open'])
})

it('names at most three files that conflict', () => {
  expect(mergeWords('Tax', { kind: 'conflict', into: 'main', paths: ['a', 'b', 'c', 'd'] })).toContain('in a, b, c and 1 more.')
})

it('makes one card of two attempts at one task', () => {
  const rows = [row('b', { parent: 'p', details: details({ group: 'g' }) }), row('a', { parent: 'p', details: details({ group: 'g' }) }), row('c', { parent: 'p', details: details({ group: 'g' }) })]
  const attempts = fanOutOf('p', 'a', rows, new Map([['a', 'fix'], ['b', 'fix'], ['c', 'other']]))!
  expect(attempts.map((one) => one.id)).toEqual(['a', 'b'])
  expect(compareHeader(attempts)).toBe('a · 2 attempts · 2 done')
  expect(fanOutOf('p', 'c', rows, new Map([['c', 'other']]))).toBeUndefined()
})

it('stops the whole tree from an idle parent and only working children from a running one', () => {
  const all = [row('p'), row('a', { parent: 'p' }), row('b', { parent: 'a', busy: true }), row('c', { parent: 'p' })]
  expect(crewOf(all[0]!, all)).toMatchObject({ running: 1, stop: ['p'] })
  expect(crewOf({ ...all[0]!, busy: true }, all).stop).toEqual(['a'])
  const paused = row('p', { details: details({ paused: true, spendLimit: { capUsd: 5, spentUsd: 5.1 } }) })
  expect(crewOf(paused, [paused]).notes).toEqual(['Spend cap of $5 reached ($5.10 spent) · send a message to continue'])
})
