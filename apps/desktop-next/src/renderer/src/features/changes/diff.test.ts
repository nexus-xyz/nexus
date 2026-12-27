import { describe, expect, it } from 'vitest'
import type { FileDiff } from '@shared/nexus-kit/protocol/types'
import { pairs, parseHunks, rowsOf } from './diff'

const hunk = { oldStart: 10, oldLines: 3, newStart: 10, newLines: 3, heading: 'load()', lines: [' a', '-b', '-c', '+d', ' e', '\\ No newline at end of file'] }
const diff: FileDiff = { file: { path: 'x.ts', status: 'modified', added: 1, removed: 2 }, hunks: [hunk] }

describe('diff rows', () => {
  it('numbers the lines of both sides', () => {
    const [parsed] = parseHunks([hunk])
    expect(parsed!.header).toBe('@@ -10,3 +10,3 @@ load()')
    expect(parsed!.lines.map((l) => [l.sign, l.old, l.new])).toEqual([[' ', 10, 10], ['-', 11, undefined], ['-', 12, undefined], ['+', undefined, 11], [' ', 13, 12]])
    expect(parsed!.lines.at(-1)!.noBreak).toBe(true)
  })

  it('puts removed beside added', () => {
    const rows = pairs(parseHunks([hunk])[0]!.lines)
    expect(rows.map(([l, r]) => [l?.text, r?.text])).toEqual([['a', 'a'], ['b', 'd'], ['c', undefined], ['e', 'e']])
  })

  it('leaves out the lines of a folded file, and places the comment box', () => {
    const hunks = () => parseHunks([hunk])
    expect(rowsOf([diff], hunks, { split: false, folded: { 'x.ts': true } })).toHaveLength(1)
    const rows = rowsOf([diff], hunks, { split: false, folded: {}, box: { path: 'x.ts', after: 2 } })
    expect(rows.map((r) => r.kind)).toEqual(['file', 'hunk', 'line', 'line', 'line', 'box', 'line', 'line'])
  })
})
