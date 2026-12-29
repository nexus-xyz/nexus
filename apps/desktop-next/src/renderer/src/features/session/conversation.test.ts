import { describe, expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { answerOf, matchesIn, offerGaveResult, turnBefore, stillRunning } from './conversation'
import { fileName, markdownOf } from './save'

const rows: Row[] = [
  { kind: 'user', key: 'u1', seq: 1, text: 'Fix it', images: [] },
  { kind: 'text', key: 't1', text: 'Looking.' },
  { kind: 'end', key: 'e1', seq: 4, status: 'success' },
  { kind: 'user', key: 'u2', seq: 5, text: 'And the tests', images: [] },
  { kind: 'text', key: 't2', text: 'Fixed the tests.' },
  { kind: 'end', key: 'e2', seq: 9, status: 'success' },
]

it('reads one turn, the whole conversation and the turn before a message', () => {
  expect(answerOf(rows, 'e2')).toBe('Fixed the tests.')
  expect(markdownOf('Fix', rows)).toBe('# Fix\n\n## You\n\nFix it\n\n## Agent\n\nLooking.\n\n## You\n\nAnd the tests\n\n## Agent\n\nFixed the tests.\n')
  expect(turnBefore(rows, 5)).toBe(4)
  expect(turnBefore(rows, 1)).toBeUndefined()
  expect(fileName('Fix the Login — redirect!')).toBe('fix-the-login-redirect.md')
  expect(matchesIn(rows, /fix/giu)).toMatchObject([{ row: 0, nth: 0 }, { row: 4, nth: 0 }])
})

describe('what an Interrupt left running', () => {
  it('counts sub-agents and commands, and says nothing of none', () => {
    expect(stillRunning([{ kind: 'agent' }, { kind: 'agent' }, { kind: 'shell' }])).toBe('2 sub-agents and 1 background command are still running.')
    expect(stillRunning([{ kind: 'shell' }])).toBe('1 background command is still running.')
    expect(stillRunning([])).toBeUndefined()
  })
})

it('knows the first result of an offer: not before its turn ends, not when it only started a session, not for other work', () => {
  const user = (text: string): Row => ({ kind: 'user', key: text, seq: 1, text, images: [] })
  const end = (key: string, status = 'completed'): Row => ({ kind: 'end', key, seq: 9, status })
  const text: Row = { kind: 'text', key: 't', text: 'Here it is.' }
  const session = (state: string): Row => ({ kind: 'nexus', key: `s${state}`, card: { type: 'session', title: 'Fix', state, url: 'https://nexus.inc' } })
  const offers: Row[] = [user('Getting started'), { kind: 'nexus', key: 'o', card: { type: 'offers', offers: [{ title: 'Fix', connectors: [] }] } }, end('e1')]
  const started = [...offers, user('Fix'), text, session('running'), end('e2')]
  expect(offerGaveResult(offers)).toBe(false)
  expect(offerGaveResult([...offers, user('Fix'), text])).toBe(false)
  expect(offerGaveResult([...offers, user('Fix'), text, end('e2')])).toBe(true)
  expect(offerGaveResult([...offers, user('Fix'), text, end('e2', 'error')])).toBe(false)
  expect(offerGaveResult([...offers, user('Something else'), text, end('e2')])).toBe(false)
  expect(offerGaveResult(started)).toBe(false)
  expect(offerGaveResult([...started, { ...text, key: 't2' }, session('done'), end('e3')])).toBe(true)
})
