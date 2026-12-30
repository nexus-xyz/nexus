import { describe, expect, it } from 'vitest'
import type { Row, ToolState } from '@/models/sessions'
import { agentLine, agentState, firstSentence, isAgentCall, reportOf, runningStep, waitingStep } from './agentCard'
import { liveCall } from './callWords'

type ToolRow = Extract<Row, { kind: 'tool' }>
let next = 0
const call = (name: string, input: Record<string, unknown>, state: ToolState = 'done', children: Row[] = [], output?: string): ToolRow => ({ kind: 'tool', key: `tool:${++next}`, id: String(next), name, input, state, children, output })
const task = (state: ToolState, children: Row[] = [], output?: string) => call('Task', { description: 'Split the PR' }, state, children, output)
const said = (text: string): Row => ({ kind: 'text', key: `item:${++next}`, text })

describe('a call that starts a sub-agent', () => {
  it('is a Task or an Agent call, and no other row', () => {
    expect(isAgentCall(task('done'))).toBe(true)
    expect(isAgentCall(call('Agent', {}))).toBe(true)
    expect(isAgentCall(call('Read', {}))).toBe(false)
    expect(isAgentCall(said('Task'))).toBe(false)
  })
})

describe('how a sub-agent stands', () => {
  it('needs the person when it, or a step of it or of its own sub-agent, waits', () => {
    expect(agentState(task('waiting'))).toBe('needs')
    const asks = call('Bash', { command: 'git push' }, 'waiting')
    const deep = task('running', [said('a'), call('Task', {}, 'running', [asks])])
    expect(agentState(deep)).toBe('needs')
    expect(waitingStep(deep)).toBe(asks)
  })

  it('runs, failed, stopped or is done by its own call', () => {
    expect(agentState(task('running'))).toBe('running')
    expect(agentState(task('failed'))).toBe('failed')
    expect(agentState(task('stopped'))).toBe('stopped')
    expect(agentState(task('denied'))).toBe('stopped')
    expect(agentState(task('done'))).toBe('completed')
  })

  it('finds the step that runs now, the deepest last', () => {
    const inner = call('Read', { file_path: 'b.ts' }, 'running')
    const row = task('running', [call('Read', { file_path: 'a.ts' }), call('Task', {}, 'running', [inner])])
    expect(runningStep(row)).toBe(inner)
    expect(runningStep(task('running', [call('Read', {})]))).toBeUndefined()
  })
})

describe('the first sentence of a report', () => {
  it('is cut at its first stop, from the first line that says something', () => {
    expect(firstSentence('\n## Each profile now allows it. Tests pass.\nMore.')).toBe('Each profile now allows it.')
    expect(firstSentence('- Six callers: a, b and c')).toBe('Six callers: a, b and c')
    expect(firstSentence('Version 1.2 is out! Next')).toBe('Version 1.2 is out!')
    expect(firstSentence('')).toBe('')
  })

  it('is what the sub-agent reported, or nothing', () => {
    expect(reportOf(task('done', [], '  Done.\n'))).toBe('Done.')
    expect(reportOf(task('done', [], '   '))).toBeUndefined()
    expect(reportOf(task('done'))).toBeUndefined()
  })
})

describe('the line of a closed card', () => {
  it('says what it asks, with what it is about', () => {
    expect(agentLine(task('running', [call('Bash', { command: 'git push -u origin pr2' }, 'waiting')]))).toBe(liveCall('Wants to run a command', 'git push -u origin pr2'))
    expect(agentLine(task('waiting'))).toBe(liveCall(''))
  })

  it('plays the call that runs, or says that it thinks or starts', () => {
    expect(agentLine(task('running', [call('Read', { file_path: 'src/a.ts' }, 'running')]))).toBe(liveCall('Reading', 'src/a.ts'))
    expect(agentLine(task('running', [said('Looking.')]))).toBe(liveCall('Thinking…'))
    expect(agentLine(task('running'))).toBe(liveCall('Starting…'))
  })

  it('says the first sentence of the report, or of the error, once it ends', () => {
    expect(agentLine(task('done', [], 'Six callers. All in billing.'))).toBe(liveCall('Six callers.'))
    expect(agentLine(task('done'))).toBe(liveCall('Done'))
    expect(agentLine(task('failed', [], 'ReferenceError: jest is not defined\n  at x'))).toBe(liveCall('ReferenceError: jest is not defined'))
    expect(agentLine(task('stopped'))).toBe(liveCall(''))
  })
})
