import { describe, expect, it } from 'vitest'
import { buildRows, nowLine, openApproval } from './timeline'
import type { StoredEvent, WbEvent } from './types'

let seq = 0
const ev = (event: WbEvent): StoredEvent => ({ threadId: 't', seq: ++seq, at: 0, event })

describe('buildRows', () => {
  it('pairs a tool with its result and switches to the done verb', () => {
    const rows = buildRows([ev({ kind: 'tool', id: 'a', name: 'Bash', input: { command: 'npm test' }, parent: null }), ev({ kind: 'toolResult', id: 'a', output: 'ok', isError: false })], [])
    expect(rows).toMatchObject([{ type: 'tool', verb: 'Ran', summary: 'npm test', output: 'ok', done: true }])
  })

  it('hides subagent events and drafts with a parent', () => {
    const rows = buildRows([ev({ kind: 'text', id: 'x', text: 'inner', parent: 'task1' })], [{ id: 'y', text: 'inner draft', parent: 'task1' }])
    expect(rows).toEqual([])
  })

  it('drops a draft once its final text is stored', () => {
    const rows = buildRows([ev({ kind: 'text', id: 'm', text: 'Done.', parent: null })], [{ id: 'm', text: 'Do', parent: null }])
    expect(rows).toMatchObject([{ type: 'text', text: 'Done.', streaming: false }])
  })

  it('closes an approval when it is resolved', () => {
    const events = [ev({ kind: 'approval', requestId: 'r', tool: 'Bash', input: { command: 'rm x' } })]
    expect(openApproval(buildRows(events, []))?.requestId).toBe('r')
    events.push(ev({ kind: 'approvalResolved', requestId: 'r', decision: 'deny' }))
    expect(openApproval(buildRows(events, []))).toBeNull()
  })
})

describe('nowLine', () => {
  it('names the running tool', () => {
    expect(nowLine(buildRows([ev({ kind: 'tool', id: 'b', name: 'Edit', input: {}, parent: null })], []))).toBe('Editing')
  })
})
