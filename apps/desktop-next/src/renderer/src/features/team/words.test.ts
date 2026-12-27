import { expect, test } from 'vitest'
import { doing, nameOf, ownStatus, split } from './words'

const person = (id: string, online: boolean) => ({ id, email: `${id}@example.com`, online })

test('your row is kept apart, and online teammates come first', () => {
  const { own, others } = split([person('ana', false), person('Me', true), person('bo', true)], 'me@example.com')
  expect(own?.id).toBe('Me')
  expect(others.map(({ id }) => id)).toEqual(['bo', 'ana'])
})

test('what a teammate does, and who they are without a name', () => {
  expect(doing({ ...person('a', true), activity: { kind: 'agents', count: 12 } })).toBe('running 9+ agents')
  expect(doing({ ...person('a', true), activity: { kind: 'idle' } })).toBeUndefined()
  expect(doing({ ...person('a', false), activity: { kind: 'chatting' } })).toBeUndefined()
  expect(nameOf(person('kit', true))).toBe('kit')
  expect(ownStatus(false, false)).toBe('Hidden from teammates')
})
