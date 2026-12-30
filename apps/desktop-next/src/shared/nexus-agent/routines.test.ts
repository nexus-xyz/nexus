import { expect, it } from 'vitest'
import { saidOf } from './events'
import { keptFrom, proposalOf, routineOf, routinesOf, timesOf } from './routines'

const routine = { id: 'r2', title: 'My PRs', prompt: 'sum up my PRs', said: 'every weekday sum up my PRs', schedule: { at: '09:00', days: ['mon', 'fri'], timezone: 'UTC' }, nextRunAt: null, paused: false, since: '2026-12-20T10:00:00Z', lastRun: null }

it('reads no times that it is not sure of', () => {
  expect(timesOf({ at: '09:00', timezone: 'UTC' })).toMatchObject({ days: [0, 1, 2, 3, 4, 5, 6] })
  expect(timesOf({ at: '09:00', days: ['fri', 'mon', 'mon'], timezone: 'UTC' })).toMatchObject({ days: [1, 5] })
  for (const wrong of [{ at: '25:00', timezone: 'UTC' }, { at: '09:00' }, { at: '09:00', days: ['mon', 'someday'], timezone: 'UTC' }, { at: '09:00', days: [], timezone: 'UTC' }, { at: '09:00', everySeconds: 600, timezone: 'UTC' }, { everySeconds: '10m', timezone: 'UTC' }]) expect(timesOf(wrong), JSON.stringify(wrong)).toBeUndefined()
})

it('lists what reads, without the morning look, which has a switch of its own', () => {
  expect(routinesOf({ routines: [{ ...routine, id: 'r1', look: { conversation: 'c' } }, routine, { ...routine, id: 'rtn_1' }] }).map(({ id }) => id)).toEqual(['r2'])
})

it('knows the offer that was kept already', () => {
  const offer = proposalOf(routine)!
  const kept = routineOf(routine)!
  expect(keptFrom([kept], offer)).toBe(kept)
  expect(keptFrom([kept], { ...offer, said: 'every monday sum up my PRs' })).toBeUndefined()
})

it('offers one to keep only when it reads whole, and says the words otherwise', () => {
  const says = (offer: object) => saidOf([{ kind: 'notice', topic: 'routines', state: 'proposed', text: 'I can do this.', routine: offer }], 't').events.map(({ kind }) => kind)
  expect(says(routine)).toEqual(['nexusCard'])
  expect(says({ ...routine, schedule: { at: 'noon', timezone: 'UTC' } })).toEqual(['text'])
})
