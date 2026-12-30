import { describe, expect, it } from 'vitest'
import type { LiveSession, Row, ToolState } from '@/models/sessions'
import { isAhead } from './thinks'

const tool = (state: ToolState, name = 'Bash'): Row => ({ kind: 'tool', key: 'tool:1', id: '1', name, input: {}, state, children: [] })
const at = (last: Row | undefined, more: Partial<LiveSession> = {}) => isAhead({ rows: last ? [last] : [], turn: { id: 't', startedAt: '2026-12-30T10:00:00Z' }, prompts: [], status: undefined, ...more } as unknown as LiveSession)

describe('the moment before a step', () => {
  it('is after a message, a finished call and finished words', () => {
    expect(at({ kind: 'user', key: 'item:1', text: 'Hi', images: [] } as unknown as Row)).toBe(true)
    for (const state of ['done', 'failed', 'denied'] as const) expect(at(tool(state))).toBe(true)
    expect(at({ kind: 'text', key: 'item:1', text: 'So' } as Row)).toBe(true)
  })
  it('is not while a row says what goes on', () => {
    for (const state of ['running', 'waiting'] as const) expect(at(tool(state))).toBe(false)
    expect(at({ kind: 'text', key: 'item:1', text: 'So', streaming: true } as Row)).toBe(false)
    expect(at({ kind: 'thinking', key: 'item:1', text: 'Hm' } as Row)).toBe(false)
  })
  it('is not when no turn runs, a request waits, or the state says more', () => {
    expect(at(tool('done'), { turn: undefined })).toBe(false)
    expect(at(tool('done'), { prompts: [{}] as never })).toBe(false)
    expect(at(tool('done'), { status: { label: 'Trying again' } as never })).toBe(false)
  })
})
