import { expect, it } from 'vitest'
import { askOf, contextOf } from './context'

const items = contextOf({
  items: [
    { kind: 'connector', id: 'gmail', label: 'Gmail', detail: 'sam@acme.test' },
    { kind: 'person', id: 'p1', label: 'Kim' },
    { kind: 'person', id: 'p2', label: 'Kim Lee' },
    { kind: 'conversation', id: 'c1', label: 'Kim' },
    { kind: 'note', id: 'n1', label: 'Short answers, and no meetings before 10:00, also on Fridays.' },
    { kind: 'errand', id: 'e1', label: 'Taxes' },
    { kind: 'person', id: 'bad\nid', label: 'Bad' },
    { kind: 'person', id: 'p3', label: ' ' },
  ],
})

it('gives each thing a name of its own, and leaves out what this app does not know', () => {
  expect(items.map(({ name }) => name)).toEqual(['Gmail', 'Kim', 'Kim Lee', 'Kim (2)', 'Short answers, and no meetings before'])
})

it('sends what the words name, the longest name first', () => {
  expect(askOf('Ask @Kim Lee and @kim, in @Gmail', items)).toEqual({ message: 'Ask @Kim Lee and @kim, in @Gmail', context: [{ kind: 'person', id: 'p2' }, { kind: 'person', id: 'p1' }, { kind: 'connector', id: 'gmail' }] })
  expect(askOf('What did I say in @Kim (2)?', items).context).toEqual([{ kind: 'conversation', id: 'c1' }])
})

it('takes no name from an address or from a longer word', () => {
  expect(askOf('Write to me@gmail and @Kimberly', items)).toEqual({ message: 'Write to me@gmail and @Kimberly' })
})

it('a skill goes beside the words, and only at the start', () => {
  expect(askOf('/watch PR 482 with @Kim', items)).toEqual({ message: 'PR 482 with @Kim', skill: 'watch', context: [{ kind: 'person', id: 'p1' }] })
  expect(askOf('/brief', items)).toEqual({ message: '/brief', skill: 'brief' })
  expect(askOf('see /watch it', items)).toEqual({ message: 'see /watch it' })
  expect(askOf('/errand taxes', items)).toEqual({ message: '/errand taxes' })
})

it('says what is wrong before anything is asked', () => {
  expect(askOf('/remember ', items).wrong).toBe('Write what it is about after /remember.')
  const many = contextOf({ items: Array.from({ length: 9 }, (_, n) => ({ kind: 'person', id: `p${n}`, label: `P${n}` })) })
  expect(askOf(many.map(({ name }) => `@${name}`).join(' '), many).wrong).toMatch(/8 things at most/)
})
