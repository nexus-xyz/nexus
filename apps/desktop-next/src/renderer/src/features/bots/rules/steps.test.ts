import { expect, it } from 'vitest'
import type { RunEvent } from '@shared/rest/bots'
import { rowsOf, stoppedIn } from './steps'

const log = (...bodies: (Record<string, unknown> | null)[]): RunEvent[] => bodies.map((body, at) => ({ seq: at * 3 + 1, at: at * 1000, body }))
const said = (events: RunEvent[], reason?: 'budget_limit') => rowsOf(events, { reason: reason && { code: reason } }).map((row) => ('text' in row ? row.text : row.kind))
const text = (words: string) => ({ kind: 'text', id: words, text: words })
const end = (status: string) => ({ kind: 'turnEnd', turnId: 't', status })

it('leaves out the prompt that Gateway made, and shows a later message', () => {
  expect(said(log({ kind: 'user', text: "You're Triage. Hi" }, text('Hello'), { kind: 'user', text: 'More' }, end('completed')))).toEqual(['Hello', 'More', 'end'])
})
it('leaves out the line that tells the outcome, which is for Nexus', () => {
  const events = log({ kind: 'user', text: 'x' }, text('All green.\n\n  OUTCOME: done, all green'), text('OUTCOME: done'), text('Its OUTCOME: was good.'))
  expect(said(events)).toEqual(['All green.', 'Its OUTCOME: was good.'])
})
it('says where a step was not kept, and offers no approval to answer', () => {
  const events = log({ kind: 'user', text: 'x' }, { kind: 'tool', id: 'a', name: 'Bash', input: {} }, { kind: 'approval', requestId: 'r', toolUseId: 'a', tool: 'Bash', input: {} }, null)
  expect(said(events)).toEqual(['tool', "Some steps weren't saved."])
  expect(rowsOf(events, {})[0]).toMatchObject({ state: 'running' })
})
it('does not say a refused budget again in raw words', () => {
  const events = log({ kind: 'user', text: 'x' }, text('I will look.'), { kind: 'error', text: '402' }, { kind: 'notice', text: '402' }, text(' API Error: 402'), end('error'))
  expect(said(events, 'budget_limit')).toEqual(['I will look.'])
  expect(said(events)).toContain('402')
})
it('knows a run that the person stopped', () => {
  expect(stoppedIn(log(text('a'), end('interrupted')))).toBe(true)
  expect(stoppedIn(log(text('a'), end('completed')))).toBe(false)
})
