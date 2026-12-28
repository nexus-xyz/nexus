import { expect, it } from 'vitest'
import { areaOf } from './shown'

it('lists a key where it works, whatever its group in the search box', () => {
  expect(areaOf({ id: 'pane.toggle', group: 'Session' })).toBe('Workbench')
  expect(areaOf({ id: 'session.delete', group: 'Session' })).toBe('In a session')
  expect(areaOf({ id: 'session.new', group: 'Session' })).toBe('Session list')
  expect(areaOf({ id: 'model.pick', group: 'Session' })).toBe('Message box')
  expect(areaOf({ id: 'palette.open' })).toBe('App')
})
