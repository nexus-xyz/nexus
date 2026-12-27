import { expect, it } from 'vitest'
import { missing, promptFor } from './words'

it('starts the message with the issue, which names the branch', () => {
  const text = promptFor({ id: 'ACME-12', title: 'Fix the login loop', url: 'https://linear.example/x/issue/ACME-12', state: 'Todo' })
  expect(text.split('\n')[0]).toBe('ACME-12: Fix the login loop')
  expect(text).toContain('https://linear.example/x/issue/ACME-12')
})
it('tells missing setup from a read that failed, and offers a fix only to who can', () => {
  expect(missing('connection_required', false)?.fix?.label).toBe('Connect Linear')
  expect(missing('connector_disabled', false)?.fix).toBeUndefined()
  expect(missing('connector_disabled', true)?.fix).toBeDefined()
  expect(missing('upstream_error', true)).toBeUndefined()
  expect(missing(undefined, true)).toBeUndefined()
})
