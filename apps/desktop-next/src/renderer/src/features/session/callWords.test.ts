import { describe, expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { callNow, liveCall } from './callWords'

const call = (name: string, input: Record<string, unknown>): Extract<Row, { kind: 'tool' }> => ({ kind: 'tool', key: 'tool:1', id: '1', name, input, state: 'running', children: [] })

describe('the words of a call that runs', () => {
  it('are its service, its words and what it is about, a line each', () => {
    expect(liveCall('Reading', 'a.ts', 'linear')).toBe('linear\nReading\na.ts')
    expect(liveCall('Thinking…')).toBe('\nThinking…\n')
  })

  it('say what it is about short, or whole', () => {
    const long = `echo ${'x'.repeat(100)}`
    expect(callNow(call('Bash', { command: long })).split('\n')[2]).toHaveLength(91)
    expect(callNow(call('Bash', { command: long }), true)).toBe(liveCall('Running', long))
    expect(callNow(call('mcp__claude_ai_Linear__list_issues', {})).split('\n').slice(0, 2)).toEqual(['Linear', 'Linear · List issues'])
  })
})
