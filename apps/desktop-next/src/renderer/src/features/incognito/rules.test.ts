import { expect, test } from 'vitest'
import type { Model } from '@shared/rest/policy'
import { asksToClose, backendOf, factsOf, forced, modelsFor, offered } from './rules'

const model = (id: string, more: Partial<Model> = {}): Model => ({ id, name: id, provider: 'p', description: '', context: 0, maxOutput: 0, inputUsd: '', outputUsd: '', allowed: true, comingSoon: false, service: false, surfaces: ['chat'], searches: false, zdr: true, ...more })

test('a session asks its engine, whatever the organization says of chats', () => {
  expect(offered({ chat: false, policy: undefined, engine: true })).toBe(true)
  expect(offered({ chat: false, policy: 'allowed', engine: false })).toBe(false)
})

test('a cloud chat follows the organization: no setting or "off" hides the toggle, "required" forces it on', () => {
  expect(offered({ chat: true, policy: null, engine: true })).toBe(false)
  expect(offered({ chat: true, policy: 'off', engine: true })).toBe(false)
  expect(offered({ chat: true, policy: 'allowed', engine: false })).toBe(true)
  expect([forced('required'), forced('allowed')]).toEqual([true, false])
})

test('a model whose host may keep requests is locked, and one that is not for chat is left out', () => {
  const { open, locked } = modelsFor([model('zdr'), model('keeps', { zdr: false }), model('voice', { service: true })])
  expect(open.map(({ id }) => id)).toEqual(['zdr'])
  expect(locked.map(({ id }) => id)).toEqual(['keeps'])
})

test('closing asks first only when the chat has messages', () => {
  expect(asksToClose([])).toBe(false)
  expect(asksToClose([{ role: 'user', content: 'hi' }])).toBe(true)
})

test('the hero promises zero-retention models only where Nexus picks the host', () => {
  expect(factsOf('cloud', true)).toEqual(['Not saved to your chats', 'No memory used or saved', 'Zero-retention models only'])
  expect(factsOf('plan', false)).toEqual(['Not saved to your sessions', 'No memory used or saved', "Your plan's terms apply"])
  expect(factsOf('key', false).at(-1)).toBe("Your provider's terms apply")
  expect(factsOf('local', false).at(-1)).toBe('Nothing leaves this device')
})

test('the line under the box names what runs the chat', () => {
  expect(backendOf({ cloud: true, provider: 'subscription:claude:own' })).toBe('cloud')
  expect(backendOf({ cloud: false, provider: 'nexus' })).toBe('cloud')
  expect(backendOf({ cloud: false, provider: 'subscription:codex:own' })).toBe('plan')
  expect(backendOf({ cloud: false, provider: 'anthropic-key' })).toBe('key')
  expect(backendOf({ cloud: false, provider: 'ollama' })).toBe('local')
})
