import { describe, expect, it } from 'vitest'
import type { AgentRun } from '@shared/rest/overview'
import type { Call } from '@shared/rest/usage'
import { hourCalls, newest, rate, routesOf, took, versusYesterday, working } from './overviewNumbers'

const now = Date.parse('2026-12-25T12:00:00Z')
const run = (id: string, more: Partial<AgentRun> = {}): AgentRun => ({ id, agent: 'claude', model: 'claude-opus-5-6', person: 'Ana', status: 'succeeded', startedAt: '2026-12-25T10:00:00Z', tookMs: 60_000, access: 'byok', ...more })
const call = (minutesAgo: number, more: Partial<Call> = {}) => ({ at: new Date(now - minutesAgo * 60_000).toISOString(), status: 'settled', costUsd: '0.012345', product: 'agents', model: 'claude-opus-5-6', userId: 'u_ana', agentSessionId: '', ...more }) as Call

describe("the organization's Overview", () => {
  it('joins the calls of the last hour by who made them and the model', () => {
    const calls = [call(5, { agentSessionId: 'a' }), call(6, { agentSessionId: 'a', userId: 'u_sam' }), call(7, { status: 'refused', costUsd: '0', agentSessionId: 'a' }), call(8, { status: 'released' }), call(9, { product: 'core', model: 'gpt-5-codex' }), call(90, { product: 'chat' })]
    expect(routesOf(calls, [run('a')], now)).toEqual({
      lastHour: true,
      rows: [
        { key: 'Claude Code Opus 5.6', from: 'Claude Code', model: 'Opus 5.6', calls: 3, people: 2, blocked: 1, micros: 24690 },
        { key: 'API GPT-5 Codex', from: 'API', model: 'GPT-5 Codex', calls: 1, people: 1, blocked: 0, micros: 12345 },
      ],
    })
  })
  it('shows the latest calls when the hour was quiet, and folds the small ones', () => {
    const quiet = routesOf(Array.from({ length: 8 }, (_, i) => call(100 + i, { model: `model-${i}` })), [], now)
    expect(quiet.lastHour).toBe(false)
    expect(quiet.rows).toHaveLength(6)
    expect(quiet.rows.at(-1)).toMatchObject({ from: '3 others', calls: 3, micros: 37035 })
  })
  it('says a change against yesterday in plain words', () => {
    expect([versusYesterday(12, 10), versusYesterday(5, 10), versusYesterday(3, 3), versusYesterday(3, 0), versusYesterday(0, 0)]).toEqual(['+20% against yesterday', '−50% against yesterday', 'Same as yesterday', 'None yesterday', 'None yesterday either'])
    expect([rate(0.0123), rate(0.4)]).toEqual(['1.2%', '40%'])
  })
  it('puts the agents that work now first, with their time so far', () => {
    const runs = [run('old', { startedAt: '2026-12-24T10:00:00Z' }), run('done'), run('busy', { status: 'running', startedAt: '2026-12-25T10:55:00Z', tookMs: null, agent: 'codex' })]
    expect(newest(runs).map((one) => one.id)).toEqual(['busy', 'done', 'old'])
    expect(took(runs[2]!, now)).toBe('1 h 5 min')
    expect(took(run('lost', { status: 'lost', tookMs: null }), now)).toBe('–')
    expect(working(runs)).toBe('1 Codex')
    expect(working([])).toBe('None working now')
  })
})

it('loads the whole hour and stops at older calls', async () => {
  const cursors: (string | undefined)[] = []
  const data = await hourCalls(async (cursor) => {
    cursors.push(cursor)
    return cursor ? { calls: [call(60), call(61)], nextCursor: 'older' } : { calls: [call(1)], nextCursor: 'next' }
  }, now, new AbortController().signal)
  expect(cursors).toEqual([undefined, 'next'])
  expect(routesOf(data.calls, [], now).rows[0]).toMatchObject({ calls: 2, micros: 24690 })
})

it('stops after some pages of a busy hour, and says that it is not the whole hour', async () => {
  let asked = 0
  const data = await hourCalls(async () => ({ calls: [call(1)], nextCursor: `page-${++asked}` }), now, new AbortController().signal)
  expect([asked, data.calls.length, data.whole]).toEqual([5, 5, false])
})
