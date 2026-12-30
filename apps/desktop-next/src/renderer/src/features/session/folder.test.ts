import { describe, expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { agentFolder } from './folder'

let next = 0
const call = (name: string, input: Record<string, unknown>): Row => ({ kind: 'tool', key: `tool:${++next}`, id: String(next), name, input, state: 'done', children: [] })

describe("a sub-agent's folder", () => {
  it('comes from its commands, also through the terminal tool, and from nothing else', () => {
    const said: Row = { kind: 'text', key: 'item:1', text: 'cd /said && ls' }
    expect(agentFolder([said, call('Read', { file_path: '/x/a.ts', command: 'cd /no && ls' }), call('mcp__nexus_app__terminal_run', { command: 'cd /wt && ls' })])).toBe('/wt')
    expect(agentFolder([call('Bash', { command: 'cd /repo && npm test' })])).toBe('/repo')
    expect(agentFolder([call('Bash', { command: 42 })])).toBeUndefined()
    expect(agentFolder([])).toBeUndefined()
  })
})
