import { expect, test } from 'vitest'
import { GatewayError } from './gateway'
import { refusalOf, refused } from './ipc'

// A structured clone is what a message port and the context bridge do: an Error loses every field of its own.
const across = <T>(value: T) => structuredClone(value)

test('a screen on desktop can branch on the code and status of a refusal', () => {
  const error = new GatewayError('Not there.', 404, 'not_found', { token: 'secret' })
  expect(across(error)).not.toHaveProperty('status')
  const arrived = refused(across(refusalOf(error)))
  expect(arrived).toBeInstanceOf(Error)
  expect(arrived).toMatchObject({ message: 'Not there.', code: 'not_found', status: 404 })
  expect(JSON.stringify(refusalOf(error))).not.toContain('secret')
})

test('an error without them, and one from the bridge itself, stay as they are', () => {
  expect(refusalOf(new Error('No.'))).toEqual({ message: 'No.' })
  const restarted = new Error('The connection restarted.')
  expect(refused(restarted)).toBe(restarted)
  expect(refused(new Error("Error invoking remote method 'app.openFile': Error: No such file.")).message).toBe('No such file.')
})
