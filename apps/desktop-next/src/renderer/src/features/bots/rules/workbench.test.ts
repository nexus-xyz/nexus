import { expect, it } from 'vitest'
import { readRun } from '@shared/rest/bots/calls'
import { candidatesOf, workbenchSessionOf } from './workbench'

const run = (id: string, over: object = {}) => readRun({ id, status: 'done', ...over })!
const talk = { session: 'ses_talk', generation: 2, needsSignIn: false }

it("looks into the bot's conversation on this computer first, then Gateway's, then each run's session from the newest", () => {
  const runs = [run('r2', { sessions: [{ id: 'ses_r2', role: 'run' }] }), run('r1', { turn: { kind: 'message', generation: 2, state: 'done', sessionId: 'ses_turn' } }), run('r0', { sessions: [{ id: 'ses_r2', role: 'run' }] })]
  expect(candidatesOf(runs, talk, 'ses_local')).toEqual(['ses_local', 'ses_talk', 'ses_r2', 'ses_turn'])
})

it("takes the conversation for a turn of its generation that names no session, and skips workers' sessions", () => {
  const runs = [run('r1', { turn: { kind: 'message', generation: 2, state: 'done' }, sessions: [{ id: 'ses_worker', role: 'worker' }] })]
  expect(candidatesOf(runs, talk, undefined)).toEqual(['ses_talk'])
})

it('picks the first session this app reaches, and none when it reaches none, as for a cloud bot', () => {
  const runs = [run('r2', { sessions: [{ id: 'ses_cloud', role: 'run' }] }), run('r1', { sessions: [{ id: 'ses_here', role: 'run' }] })]
  expect(workbenchSessionOf(runs, undefined, undefined, (one) => one === 'ses_here')).toBe('ses_here')
  expect(workbenchSessionOf(runs, talk, 'ses_local', () => false)).toBeUndefined()
  expect(workbenchSessionOf([], undefined, undefined, () => true)).toBeUndefined()
})
