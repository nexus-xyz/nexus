import { expect, test } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import incognito, { HISTORY, policyChange, policyOf, type Said, sendBody, startBody } from './incognito'
import org from './org/calls'

const turns = (n: number): Said[] => Array.from({ length: n }, (_, at) => ({ role: at % 2 ? 'assistant' : 'user', content: `t${at}` }))

test('an incognito chat starts with incognito: true, and its model when one was picked', () => {
  expect(startBody()).toEqual({ incognito: true })
  expect(startBody('m1')).toEqual({ incognito: true, model: 'm1' })
})

test('a message carries the last 100 turns before it, oldest first', () => {
  const body = sendBody('now', turns(130), true) as { history: Said[] }
  expect(body.history).toHaveLength(HISTORY)
  expect(body.history[0]!.content).toBe('t30')
  expect(body.history.at(-1)!.content).toBe('t129')
})

test('a chat that is not incognito sends no history', () => {
  expect(sendBody('now', turns(3), false)).not.toHaveProperty('history')
})

test('the send posts the history to the chat and answers what the assistant said', async () => {
  const sent: unknown[] = []
  const rest = { post: async (path: string, body: unknown) => (sent.push([path, body]), { messages: [{ role: 'user', content: 'q' }, { role: 'assistant', content: 'a' }] }) } as unknown as Rest
  const answer = await incognito['incognito.send']!({ session: 's/1', content: 'q', history: turns(2) }, rest)
  expect(answer).toBe('a')
  expect(sent).toEqual([['/v1/chat/sessions/s%2F1/messages', { content: 'q', stream: false, history: turns(2) }]])
})

test("Gateway's refusal reads as the chat's words", async () => {
  const rest = { post: async () => Promise.reject(new GatewayError('x', 403, 'incognito_off', null)) } as unknown as Rest
  await expect(incognito['incognito.start']!({}, rest)).rejects.toThrow('Your organization turned incognito chats off.')
})

test('the setting counts only when Gateway reports it with a known value', () => {
  expect(policyOf({})).toBeNull()
  expect(policyOf({ incognito: 'maybe' })).toBeNull()
  expect(policyOf({ incognito: 'required' })).toBe('required')
})

test("the organization's choice is written to the incognito field of its settings", async () => {
  const sent: unknown[] = []
  const rest = { put: async (path: string, body: unknown) => void sent.push([path, body]) } as unknown as Rest
  await org['org.setSetting']!(policyChange('required'), rest)
  expect(sent).toEqual([['/v1/orgs/settings', { incognito: 'required' }]])
})

test('organization settings leave the row out while Gateway does not report the setting', async () => {
  const read = (settings: object) => org['org.settings']!(undefined, { shared: async () => settings } as unknown as Rest) as Promise<{ incognito?: string }>
  expect(await read({})).not.toHaveProperty('incognito')
  expect((await read({ incognito: 'off' })).incognito).toBe('off')
})
