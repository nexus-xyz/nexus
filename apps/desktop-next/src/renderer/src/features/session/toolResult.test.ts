import { describe, expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { tookOf, tookTogether } from './steps'
import { exitOf, foundOf, reasonOf } from './toolResult'

type ToolRow = Extract<Row, { kind: 'tool' }>
const call = (name: string, output: string, more: Partial<ToolRow> = {}): ToolRow => ({ kind: 'tool', key: 'k', id: 'i', name, input: {}, state: 'done', output, children: [], ...more })
const linear = 'mcp__linear__list_issues'

describe('what a call found', () => {
  it('counts only what the answer says', () => {
    expect(foundOf(call('Grep', 'Found 3 files\na\nb\nc'))).toBe('3 files')
    expect(foundOf(call('Glob', 'src/a.ts\nsrc/b.ts'))).toBe('2 files')
    expect(foundOf(call('Glob', 'No files found'))).toBe('Nothing found')
    expect(foundOf(call('Bash', 'Found 3 files'))).toBeUndefined()
  })

  it('reads the one list in the answer of a service', () => {
    expect(foundOf(call(linear, '{"issues":[1,2],"next":null}'))).toBe('2 issues')
    expect(foundOf(call(linear, '{"entries":[1]}'))).toBe('1 result')
    expect(foundOf(call(linear, '[1,2,3]'))).toBe('3 results')
    // Two lists: which one it is about is a guess.
    expect(foundOf(call(linear, '{"issues":[1],"labels":[]}'))).toBeUndefined()
    expect(foundOf(call(linear, 'Two issues are open'))).toBeUndefined()
    expect(foundOf(call(linear, '{"issues":[1,2'))).toBeUndefined()
    expect(foundOf(call(linear, '{"issues":[1]}', { truncated: true }))).toBeUndefined()
    expect(foundOf(call(linear, '{"issues":[1]}', { state: 'failed' }))).toBeUndefined()
  })
})

describe('why a call failed', () => {
  it('says the first line that says something', () => {
    expect(reasonOf('Error: Connection timed out.\nat x')).toBe('Connection timed out')
    expect(reasonOf('Exit code 2\n\nnpm ERR! no test')).toBe('npm ERR! no test')
    expect(reasonOf('{"error":{"message":"Not in the channel"}}')).toBe('Not in the channel')
    expect(reasonOf('<tool_use_error>File has not been read</tool_use_error>')).toBe('File has not been read')
    expect(reasonOf('')).toBeUndefined()
    expect(exitOf('Exit code 2\nno')).toBe('2')
  })
})

describe('how long it took', () => {
  it('says no time that nobody notices', () => {
    expect([undefined, 40, 820, 3_000, 9_940].map(tookOf)).toEqual([undefined, undefined, '0.8 s', '3 s', '9.9 s'])
  })

  it('counts calls that ran at once only once, and not what lies between', () => {
    const ran = (began: number, ms: number) => call('Read', '', { began, ms })
    expect(tookTogether([ran(0, 1_000), ran(500, 1_000), ran(600, 100), ran(9_000, 500)])).toBe(2_000)
    expect(tookTogether([call('Read', '')])).toBeUndefined()
  })
})
