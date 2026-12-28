import { expect, test } from 'vitest'
import { raiseAsks } from './trust'

test('only a step up asks', () => {
  expect(raiseAsks('Triage', 'ask_first', 'trusted')).toBe('Let Triage send without asking?')
  expect(raiseAsks('Triage', 'trusted', 'ask_first')).toBeUndefined()
  expect(raiseAsks('Triage', 'never', 'ask_first')).toBe('Let Triage ask you to send?')
  expect(raiseAsks('Triage', undefined, 'replies')).toBe('Let Triage send replies without asking?')
  expect(raiseAsks('Triage', undefined, undefined)).toBeUndefined()
})
