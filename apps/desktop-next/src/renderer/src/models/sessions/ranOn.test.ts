import { expect, test } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { keeps, movedOf, noted } from './ranOn'

const on = (account: string | undefined, more: object = {}) =>
  ({ id: 's', agent: 'claude', busy: false, lastTurn: { state: 'done' }, details: { provider: 'subscription:claude:own', ...(account && { account }) }, ...more }) as SessionRow

test('before its agent started, nobody knows the account', () => {
  const row = on(undefined, { lastTurn: undefined })
  expect(noted(undefined, row)).toBeUndefined()
  expect(movedOf({ agent: 'claude', held: 'a_2', been: [] }, row)).toBeUndefined()
})

test('the account it is first seen on is the one to keep', () => {
  expect(noted(undefined, on('a_2'))).toEqual({ agent: 'claude', held: 'a_2', been: ['a_2'] })
})

test('another account than the one picked is told of, and Nexus credits too', () => {
  const was = { agent: 'claude', held: 'a_2', been: ['a_2'] }
  expect(movedOf(was, on('a_2'))).toBeUndefined()
  expect(movedOf(was, on(undefined))).toEqual({ from: 'a_2', to: '' })
  expect(movedOf(was, on(undefined, { details: { provider: 'nexus' } }))).toEqual({ from: 'a_2', to: 'nexus:nexus' })
  expect(noted(was, on(undefined))).toEqual({ ...was, been: ['a_2', ''] })
})

test('another agent is a choice of the person', () => {
  const was = { agent: 'claude', held: 'a_2', been: ['a_2'] }
  const row = on(undefined, { agent: 'codex' })
  expect(movedOf(was, row)).toBeUndefined()
  expect(noted(was, row)).toEqual({ agent: 'codex', held: '', been: [''] })
})

test('an account that was picked counts once a turn runs on it', () => {
  const was = { agent: 'claude', held: 'a_2', been: [''] }
  expect(noted(was, on('a_2'))).toBeUndefined()
  expect(noted(was, on('a_2', { busy: true }))?.been).toEqual(['', 'a_2'])
})

test('a first turn that nobody saw running counts', () => {
  const was = { agent: 'claude', held: 'a_2', been: [], started: true }
  expect(noted(was, on('a_2'))?.been).toEqual(['a_2'])
  expect(noted({ ...was, started: undefined }, on('a_2'))).toBeUndefined()
})

test('the account that a limit stopped here is known as used up', () => {
  const was = { agent: 'claude', held: 'a_2', been: ['a_2'] }
  const stopped = noted(was, on('a_2', { limited: { resetsAt: '2026-12-25T10:00:00Z' } }))
  expect(stopped?.spent).toEqual({ account: 'a_2', until: '2026-12-25T10:00:00Z' })
  expect(movedOf(stopped, on(''))?.spentUntil).toBe('2026-12-25T10:00:00Z')
  expect(movedOf({ ...stopped!, held: 'a_3' }, on(''))?.spentUntil).toBeUndefined()
  expect(noted(stopped, on('a_2'))).toBeUndefined()
  // Picked another, and no message yet.
  expect(noted({ ...stopped!, held: 'a_3' }, on('a_3', { limited: { resetsAt: '2026-12-25T10:00:00Z' } }))).toBeUndefined()
})

test('it says that the conversation stays only of a move that is known to be the first', () => {
  expect(keeps([''], true, 'a_2')).toBe('The conversation and files stay.')
  expect(keeps(['', 'a_2'], true, 'a_2')).toMatch(/ran on it before, so the agent may not remember/)
  for (const [been, stayed] of [[[''], false], [['', 'a_3'], true]] as const) expect(keeps(been, stayed, 'a_2')).toMatch(/^The files stay\. If this session/)
})
