import { expect, it } from 'vitest'
import { plainError } from './errorWords'

it('says that Nexus cannot be reached, without an address or a system error', () => {
  const raw = "Nexus didn't issue the agent's tools key: error sending request for url (http://127.0.0.1:4100/v1/keys?token=abc): tcp connect error: Connection refused (os error 111)"
  const { words, details } = plainError(raw)
  expect(words).toBe("Couldn't reach Nexus. Check your connection, then try again.")
  expect(words).not.toMatch(/os error|tools key|http/)
  expect(details).toContain('os error 111')
  expect(details).not.toContain('token=abc')
})

it('keeps words that are already plain', () => {
  expect(plainError('Credit balance is too low')).toEqual({ words: 'Credit balance is too low' })
  expect(plainError('The request timed out. Try again.').words).toBe('The request timed out. Try again.')
})

it('hides the engine’s own parts, and never shows a key', () => {
  const { words, details } = plainError('workbench::store failed with sk-ant-REDACTED')
  expect(words).toBe('Something went wrong. Try again.')
  expect(details).toBe('workbench::store failed with [hidden]')
})
