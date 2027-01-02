import { expect, it } from 'vitest'
import { readRun } from '@shared/rest/bots/calls'
import { stepsOf, withLocalTurns } from './local'
import { placeOf, partOf } from './turns'

const run = (id: string, over: object = {}) => readRun({ id, status: 'done', turn: { kind: 'message', generation: 2, state: 'done' }, ...over })!

it("puts a local turn in the bot's session on this computer, where its steps are read as a cloud turn's", () => {
  const runs = withLocalTurns([run('r2'), run('r1'), run('alone', { turn: undefined })], { session: 'ses_local', generation: 2, turns: { r1: { start: 1, end: 6 }, r2: { start: 7 }, alone: { start: 20 } } })
  expect(runs.map(({ turn }) => turn && { session: turn.session, start: turn.start, end: turn.end })).toEqual([{ session: 'ses_local', start: 7, end: undefined }, { session: 'ses_local', start: 1, end: 6 }, undefined])
  expect(placeOf(runs[0]!, undefined)).toBe('ses_local')
  const steps = stepsOf([1, 6, 7, 8].map((seq) => ({ seq, at: '2027-01-01T10:00:00Z', event: { kind: 'text', text: `${seq}` } as never })), 9)
  expect(steps.kind === 'read' && partOf(steps.events, runs[1]!.turn!, 7).map(({ seq }) => seq)).toEqual([1, 6])
  expect(steps).toMatchObject({ more: true })
})

it('leaves a turn that ran on another computer, or nowhere yet, as the server has it', () => {
  expect(withLocalTurns([run('r1')], null)[0]!.turn?.start).toBeUndefined()
  expect(withLocalTurns([run('r1')], { session: 's', generation: 2, turns: {} })[0]!.turn?.session).toBeUndefined()
})
