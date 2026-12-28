import { describe, expect, it } from 'vitest'
import { callSource, payer, resumeCommand } from './runWords'

describe('an agent session', () => {
  const run = { agent: 'claude', agentSessionId: '0b1c-2d3e', status: 'succeeded', via: 'nexus', team: 'web' }
  it('resumes on the route and team it ran on, and only with plain words', () => {
    expect(resumeCommand(run)).toBe('nexus claude --gateway --team web --resume 0b1c-2d3e')
    expect(resumeCommand({ ...run, agent: 'codex', via: 'subscription', team: '' })).toBe('nexus codex --subscription resume 0b1c-2d3e')
    expect(resumeCommand({ ...run, status: 'running' })).toBeUndefined()
    expect(resumeCommand({ ...run, agentSessionId: 'x; rm -rf ~' })).toBeUndefined()
    expect(resumeCommand({ ...run, agent: 'opencode' })).toBeUndefined()
  })
  it('says who paid', () => {
    expect(payer({ agent: 'codex', via: 'subscription', access: '' })).toBe('ChatGPT plan')
    expect(payer({ agent: 'claude', via: 'nexus', access: 'byok' })).toBe("Organization's key")
  })
  it('says where a call came from', () => {
    const c = { product: 'agents', capability: '', agentSessionId: 'cs_1', chatSessionId: '' }
    expect(callSource(c, new Map([['cs_1', 'codex']]))).toBe('Codex')
    expect(callSource(c, new Map())).toBe('Coding agent')
    expect(callSource({ ...c, product: 'chat' }, new Map())).toBe('Nexus session')
    expect(callSource({ ...c, product: 'wiki', agentSessionId: '' }, new Map())).toBe('Wiki')
  })
})
