import { describe, expect, it } from 'vitest'
import type { PolicyView } from '@shared/rest/policy'
import { differs, modeOf, ruleOf, timeLeft } from './policyWords'

const known = (id: string) => id === 'anthropic/claude-opus-5-6'
const view: PolicyView = { rule: { allow: ['anthropic/*'], defaults: { chat: 'a/b', claude: 'c/d' }, extra: 1 }, allow: ['anthropic/*'], deny: [], defaults: { chat: 'a/b', claude: 'c/d' }, custom: true, migrated: false, allowed: [], effective: {}, notes: [] }

describe('model policy', () => {
  it('shows chips only for patterns a chip can stand for', () => {
    expect(modeOf([], [], known)).toBe('all')
    expect(modeOf(['anthropic/*', 'anthropic/claude-opus-5-6'], [], known)).toBe('only')
    expect(modeOf([], ['openai/*'], known)).toBe('except')
    expect(modeOf([], ['openai/gpt-4*'], known)).toBe('patterns')
    expect(modeOf(['anthropic/*'], ['openai/*'], known)).toBe('patterns')
  })
  it('keeps what the page does not edit', () => {
    expect(ruleOf(view, 'chat', { allow: [], deny: [], defaultModel: '', only: true })).toEqual({ extra: 1, defaults: { claude: 'c/d' }, allow: [] })
    expect(differs(view, 'chat', { allow: ['anthropic/*'], deny: [], defaultModel: 'a/b', only: false })).toBe(false)
  })
  it('says when a control ends', () => {
    const now = Date.parse('2026-12-23T00:00:00Z')
    expect(timeLeft('2026-12-23T03:00:00Z', now)).toBe('expires in 3h')
    expect(timeLeft('2026-12-30T00:00:00Z', now)).toBe('expires in 7d')
  })
})
