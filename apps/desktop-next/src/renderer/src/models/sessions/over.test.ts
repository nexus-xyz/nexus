import { expect, it } from 'vitest'
import { hasTurn, overRows } from './over'
import type { Row } from './timeline'

const asked: Row = { kind: 'user', key: 'user:1', text: 'Bake', images: [] }
const tool = (state: 'running' | 'waiting' | 'done', children: Row[] = []): Row => ({ kind: 'tool', key: `tool:${state}`, id: state, name: 'Bash', input: {}, state, children })
const end = (status: string): Row => ({ kind: 'end', key: `end:${status}`, seq: 9, status })

it('stops what still ran and says that the session ended in the middle', () => {
  const { rows, says } = overRows([asked, tool('done', [tool('running')]), tool('waiting')], true)
  expect(rows).toMatchObject([asked, { state: 'done', children: [{ state: 'stopped' }] }, { state: 'stopped' }])
  expect(says).toMatchObject([{ text: expect.stringContaining('before the agent finished') }])
})

it('gives the same rows for the same rows, so nothing draws again', () => {
  const all = [asked, tool('waiting'), tool('done')]
  const [one, two] = [overRows(all, true), overRows([...all], true)]
  expect(two.rows.every((row, at) => row === one.rows[at])).toBe(true)
  expect(one.rows[2]).toBe(all[2])
  expect(two.says[0]).toBe(one.says[0])
})

it('says the end once', () => {
  expect(overRows([asked, end('done')], false).says).toHaveLength(1)
  expect(overRows([asked, end('failed')], false).says).toHaveLength(0)
  // It did not start: the line under the first message says it.
  expect(overRows([], false).says).toHaveLength(0)
})

it('still has a turn to stop while a start waits for the sign-in on a machine that sleeps', () => {
  const row = { busy: false, state: 'starting', openPrompts: 1 }
  expect(hasTurn(row)).toBe(true)
  // Stopped there, it waits for nobody.
  expect(hasTurn({ ...row, state: 'running', openPrompts: 0 })).toBe(false)
  // A question that a machine slept on has no turn.
  expect(hasTurn({ ...row, state: 'running' })).toBe(false)
})
