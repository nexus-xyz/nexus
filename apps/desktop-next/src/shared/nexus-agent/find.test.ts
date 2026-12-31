import { expect, it } from 'vitest'
import type { StoredEvent } from '../nexus-kit/protocol/types'
import { cardsOf, type NexusCard, seenOf } from './cards'
import { askOf } from './context'
import { Conversation } from './conversation'
import { saidOf } from './events'
import { GETS_STARTED, LOOKS_AGAIN } from './words'

// Nexus looks for work it can take on (the service's `find`).

const AT = '2026-12-29T09:00:00Z'
const SEEN = { text: 'One check fails', connectors: ['github', 'linear'] }
const OFFER = { id: 'p1', title: 'Finish the fix', why: 'It is late.', how: 'I fix the test.', connectors: ['github'], start: { kind: 'session' } }
const ANSWER = { kind: 'answer', text: 'One fix is left.', model: 'opus', seen: [SEEN], proposals: [OFFER] }
const talk = () => new Conversation('c1', AT, () => {})
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const shown = ({ events }: Conversation) => events.map(({ event }: StoredEvent) => event as any)
const card = (one: Conversation) => shown(one).filter(({ id }) => id === 't1:seen').at(-1)?.card as NexusCard | undefined

it('goes out as the skill, and no typed command runs it', () => {
  expect(askOf(GETS_STARTED, [])).toEqual({ message: 'Getting started', skill: 'find' })
  expect(askOf(LOOKS_AGAIN, [])).toEqual({ message: 'Look again', skill: 'find' })
  for (const text of ['Getting started', '/find my keys', '/find']) expect(askOf(text, [])).toEqual({ message: text })
})

it('shows what it reads and sees in one card, which ends with the turn', () => {
  const one = talk()
  one.begin(GETS_STARTED, 't1', new AbortController(), AT)
  expect(one.title).toBe('Getting started')
  expect(card(one)).toBeUndefined()
  one.step('Reading GitHub', AT)
  expect(card(one)).toEqual({ type: 'seen', seen: [], now: 'Reading GitHub…' })
  one.thinks(AT)
  one.saw(SEEN, AT)
  one.saw({ text: ' ' }, AT)
  expect(card(one)).toEqual({ type: 'seen', seen: [SEEN], now: 'Looking for what needs your input…' })
  one.stream('One fix', AT)
  one.take(saidOf([ANSWER], 't1'), AT, 't1')
  one.end('completed', AT)
  expect(card(one)).toEqual({ type: 'seen', seen: [SEEN] })
  expect(shown(one).some(({ kind }) => kind === 'tool')).toBe(false)
})

it('stops with what it saw, and the next question is an ordinary one', () => {
  const one = talk()
  one.begin(GETS_STARTED, 't1', new AbortController(), AT)
  one.step('Reading GitHub', AT)
  one.end('interrupted', AT)
  expect(card(one)).toEqual({ type: 'seen', seen: [] })
  one.begin('What is left?', 't2', new AbortController(), AT)
  one.saw(SEEN, AT)
  one.step('Reading GitHub', AT)
  expect(shown(one).at(-1)).toMatchObject({ kind: 'tool' })
})

it('reads the same after a reload: the greeting first, what it saw, its words, its offers', () => {
  const one = talk()
  one.read([{ role: 'user', text: 'Getting started', at: AT }, { role: 'assistant', text: 'One fix is left.', at: AT, messages: [ANSWER] }, { role: 'user', text: 'Getting started', at: AT }, { role: 'user', text: 'Look again', at: AT }], Date.parse(AT))
  expect(shown(one).filter(({ kind }) => kind === 'user').map(({ text }) => text)).toEqual([GETS_STARTED, 'Getting started', LOOKS_AGAIN])
  expect(shown(one).filter(({ kind }) => ['text', 'nexusCard'].includes(kind)).map(({ card, text }) => card?.type ?? text)).toEqual(['seen', 'One fix is left.', 'offers'])
})

it('takes only what reads whole, and three offers at most', () => {
  expect(seenOf([SEEN, { text: '' }, { text: 'a', connectors: ['../x', 'slack', 'slack'] }, null])).toEqual([SEEN, { text: 'a', connectors: ['slack'] }])
  expect(cardsOf({ proposals: [{ title: ' ' }, { why: 'no title' }] })).toEqual([])
  expect(cardsOf({ proposals: [OFFER, OFFER] })).toEqual([{ type: 'offers', offers: [{ title: 'Finish the fix', why: 'It is late.', how: 'I fix the test.', connectors: ['github'] }] }])
  expect(cardsOf({ proposals: [1, 2, 3, 4].map((n) => ({ title: `${n}` })) })).toMatchObject([{ offers: [{ title: '1' }, { title: '2' }, { title: '3' }] }])
})
