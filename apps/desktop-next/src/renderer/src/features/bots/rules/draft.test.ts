import { expect, it } from 'vitest'
import { nameFix, worksIn } from './draft'

it('asks for a name, and one that is free', () => {
  expect(nameFix('Triage', ['Docs'])).toBeUndefined()
  expect(nameFix('  ', [])).toBe('Give the bot a name.')
  expect(nameFix('Triage', [' triage '])).toBe('You have a bot with this name. Pick another.')
})
it('names the projects that were picked', () => {
  expect([[], ['Web'], ['Web', 'API'], ['Web', 'API', 'Docs']].map(worksIn)).toEqual(['Pick projects', 'Web', 'Web and API', 'Web and 2 more'])
})
