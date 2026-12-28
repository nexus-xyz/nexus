import { expect, it } from 'vitest'
import { downAfter, stands, stillStopped } from './reach'

it('stays out of reach through every new try, until one gets through', () => {
  const seen = (['connecting', 'waiting', 'connecting', 'waiting', 'connecting', 'up', 'connecting'] as const).reduce<boolean[]>((all, kind) => [...all, downAfter(all.at(-1) ?? false, kind)], [])
  expect(seen).toEqual([false, true, true, true, true, false, false])
})

it('offers to go on with an agent that an update stopped, until it works again', () => {
  expect(stands({ archived: false, busy: false, state: 'running' })).toBe(true)
  expect(stands({ archived: false, busy: true, state: 'running' })).toBe(false)
  expect(stands({ archived: false, busy: false, state: 'starting' })).toBe(false)
  expect(stands({ archived: true, busy: false, state: 'running' })).toBe(false)
  expect(stands(undefined)).toBe(false)
})

it('forgets an agent that is seen at work after the update, also once it is done', () => {
  const left = [{ id: 'stopped' }, { id: 'went on' }, { id: 'not here yet' }]
  const still = stillStopped(left, (id) => ({ stopped: { busy: false }, 'went on': { busy: true } })[id])
  expect(still).toEqual([{ id: 'stopped' }, { id: 'not here yet' }])
})
