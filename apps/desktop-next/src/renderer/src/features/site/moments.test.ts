import { expect, test } from 'vitest'
import { moment } from './moments'

test('tells of an end, an error and a question, once', () => {
  expect(moment('running', 'idle')).toBe('Finished')
  expect(moment('running', 'error')).toBe('Stopped with an error')
  expect(moment('running', 'approval')).toBe('Needs your answer')
  expect(moment('idle', 'approval')).toBe('Needs your answer')
  expect(moment('approval', 'approval')).toBeUndefined()
})

test('says nothing of a session it did not see at work', () => {
  expect(moment(undefined, 'error')).toBeUndefined()
  // The person answered, or closed what failed.
  expect(moment('approval', 'running')).toBeUndefined()
  expect(moment('error', 'idle')).toBeUndefined()
})
