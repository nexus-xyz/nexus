import { expect, it } from 'vitest'
import { type Contact, messagesUrl, peopleFor } from './contacts'

const one = (given: string, family: string, phones: [string, string][] = [['_$!<Mobile>!$_', '+351 912 000 111']], nickname = ''): Contact => ({ given, family, nickname, phones })

it('finds who is meant, the best first, and only somebody with a number', () => {
  const all = [one('Mariana', 'Costa'), one('Ana', 'Souza'), one('Anabela', 'Reis'), one('Ana', ''), one('Ana', 'Lima', []), one('José', 'Melo', undefined, 'Zé')]
  expect(peopleFor(all, 'ana').map(({ name }) => name)).toEqual(['Ana', 'Ana Souza', 'Anabela Reis'])
  expect(peopleFor(all, 'jose melo').map(({ name }) => name)).toEqual(['José Melo'])
  expect(peopleFor(all, 'Ze').map(({ name }) => name)).toEqual(['José Melo'])
  expect(peopleFor(all, ' ')).toEqual([])
})

it('names each number once, with the label people read', () => {
  expect(peopleFor([one('Ana', '', [['_$!<Mobile>!$_', '+1 555-0100'], ['Work', '+15550100'], ['', '555 0101'], ['fax', 'none']])], 'Ana')[0]!.phones).toEqual([{ label: 'mobile', number: '+1 555-0100' }, { label: 'phone', number: '555 0101' }])
})

it('opens Messages with exactly the text, and nothing else gets into the address', () => {
  expect(messagesUrl('+1 (555) 0100', "It's on: 50% & more\nSee you")).toBe('sms:+15550100&body=It%27s%20on%3A%2050%25%20%26%20more%0ASee%20you')
  expect(messagesUrl(undefined, 'Hi')).toBe('sms:&body=Hi')
  for (const wrong of ['', 'abc', '555 0100 x12', '1&body=x'.repeat(9)]) expect(messagesUrl(wrong, 'Hi')).toBeNull()
  expect(messagesUrl('5550100', '  ')).toBeNull()
  expect(messagesUrl('5550100', 'Hi \ud83d')).toBeNull()
})
