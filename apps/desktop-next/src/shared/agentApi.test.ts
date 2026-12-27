import { expect, test } from 'vitest'
import { askUrl } from './agentApi'

test('the token only goes where GPUI would send it', () => {
  expect(askUrl('https://api.nexus.inc/', {})).toBe('https://agents.nexus.inc/agent/ask')
  expect(askUrl('https://gateway.example.com', {})).toBeUndefined()
  expect(askUrl('https://gateway.example.com', { setting: 'https://agents.example.com/' })).toBe('https://agents.example.com/agent/ask')
  expect(askUrl('https://api.nexus.inc', { url: 'http://agents.example.com' })).toBeUndefined()
  expect(askUrl('https://api.nexus.inc', { url: 'https://me:pw@agents.example.com' })).toBeUndefined()
  expect(askUrl('https://api.nexus.inc', { url: 'http://127.0.0.1:9/x' })).toBe('http://127.0.0.1:9/x/agent/ask')
  expect(askUrl('https://api.nexus.inc', { viaGateway: 'ON' })).toBe('https://api.nexus.inc/v1/agent/ask')
  expect(askUrl('http://127.0.0.1:5000/w/default@a', {})).toBe('http://127.0.0.1:5000/w/default@a/v1/agent/ask')
})
