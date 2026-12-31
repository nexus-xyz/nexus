import { describe, expect, it } from 'vitest'
import type { Group, Report } from '@shared/rest/usage'
import { foldMachines, MACHINES, partsOf, REST, splitDay } from './usageGroups'

const group = (key: string, spentUsd: number): Group => ({ key, label: key, calls: 1, spentUsd, share: spentUsd / 100, inputTokens: 0, outputTokens: 0, failed: 0, errorRate: null })
const report = (groups: Group[], days: Report['days'] = []): Report => ({ spentUsd: groups.reduce((sum, g) => sum + g.spentUsd, 0), calls: 0, failed: 0, refused: 0, inputTokens: 0, outputTokens: 0, stoppedUsd: 0, groups, days })
const day = (by?: Record<string, number>) => ({ date: '2026-12-01', spentUsd: 10, calls: 1, by })

describe('the parts of a bar', () => {
  it('are the five most spent, and one for the rest', () => {
    const parts = partsOf(report('abcdefg'.split('').map((key, at) => group(key, 50 - at)), [day({ a: 1 })]))
    expect(parts.map((p) => p.key)).toEqual(['a', 'b', 'c', 'd', 'e', ''])
    expect(new Set(parts.map((p) => p.tone)).size).toBe(6)
  })
  it('are none for one group, or where the server gives no amounts by day', () => {
    expect(partsOf(report([group('a', 5)], [day({ a: 1 })]))).toEqual([])
    expect(partsOf(report([group('a', 5), group('b', 4)], [day()]))).toEqual([])
  })
  it('add up to the day, whatever no part names', () => {
    const parts = partsOf(report([group('a', 5), group('b', 4), group('others', 3)], [day({ a: 1 })]))
    const split = splitDay({ a: 6, b: 3, z: 1 }, 10, parts)!
    expect(split.map((p) => [p.label, p.value])).toEqual([['a', 6], ['b', 3], [REST.label, 1]])
    // 0.1 + 0.2 is not 0.3: that crumb is no part of its own.
    expect(splitDay({ a: 0.1, b: 0.2 }, 0.3, parts)).toHaveLength(2)
  })
})

describe('cloud machines among the models', () => {
  it('are one line with their own name, and no cent is lost', () => {
    const before = report([group('m', 5), group('boat/small', 4), group('boat/large', 3)], [day({ m: 3, 'boat/small': 4, 'boat/large': 3 })])
    const after = foldMachines(before)
    expect(after.groups.map((g) => [g.key, g.spentUsd])).toEqual([[MACHINES, 7], ['m', 5]])
    expect(after.days[0]!.by).toEqual({ m: 3, [MACHINES]: 7 })
    expect(foldMachines(report([group('m', 5)])).groups).toHaveLength(1)
  })
})
