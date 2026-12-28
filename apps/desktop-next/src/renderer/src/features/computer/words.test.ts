import { expect, it } from 'vitest'
import { inEffect } from './history'
import { idleChoices, wakeChoices, wrongTime } from './words'

it('keeps a limit that the list does not have', () => {
  expect(wakeChoices().map((one) => one.value)).toEqual(['0', '1', '3', '5', '10', '25', '50', '100'])
  expect(wakeChoices(7).map((one) => one.value)).toContain('7')
  expect(idleChoices(3).map((one) => one.label)).toEqual(['Never', 'After 3 days', 'After 7 days', 'After 14 days', 'After 30 days', 'After 60 days', 'After 90 days'])
  expect(wakeChoices(5).filter((one) => one.value === '5')).toEqual([{ value: '5', label: '5 times' }])
})

it('takes a time limit from 1 to 600 seconds', () => {
  for (const good of ['1', ' 60 ', '600']) expect(wrongTime(good), good).toBe('')
  for (const bad of ['', '0', '601', '1.5', '-3', 'soon']) expect(wrongTime(bad), bad).toContain('1 to 600')
})

it("shows other agents' conversations by the organization's lock, else by the person's choice", () => {
  expect(inEffect(true, { on: false })).toBe(false)
  expect(inEffect(false, { on: true })).toBe(true)
  // A lock that says no value leaves the choice as it is.
  expect(inEffect(true, {})).toBe(true)
  expect(inEffect(false)).toBe(false)
})
