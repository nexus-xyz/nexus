import { expect, it } from 'vitest'
import type { AgentRun, SessionCounts } from '@shared/rest/analytics'
import { outcomeDone, outcomeRest, runFold, runningCount } from './tableFolds'

const counts = (more: Partial<SessionCounts> = {}): SessionCounts => ({ started: 10, succeeded: 5, failed: 2, interrupted: 1, lost: 1, success: 0.7, medianMs: 1000, ...more })

it('names Succeeded and Failed in the columns and the folded line', () => {
  const g = counts({ started: 9, succeeded: 4, failed: 3, interrupted: 1, lost: 1 })
  expect(runningCount(g)).toBe(0)
  expect(outcomeDone(g)).toBe('Succeeded 4 · Failed 3')
  expect(outcomeRest(g)).toBe('Interrupted 1 · Lost 1 · Running 0')
  expect(`${outcomeDone(counts())} · ${outcomeRest(counts())}`).toBe('Succeeded 5 · Failed 2 · Interrupted 1 · Lost 1 · Running 1')
})

it('folds every fact of the agent session columns into one line', () => {
  const run: AgentRun = {
    id: 'run_1',
    agent: 'claude',
    model: 'claude-opus-5-6',
    via: 'nexus',
    access: '',
    person: 'Ana',
    userId: 'u_ana',
    team: 'web',
    cwd: '/work',
    agentSessionId: 'agent-1',
    status: 'succeeded',
    exitCode: 0,
    startedAt: '2026-12-25T10:00:00Z',
    durationMs: 65_000,
    calls: 2,
    costUsd: 0.42,
    inputTokens: null,
    outputTokens: null,
    estimateUsd: null,
  }
  expect(runFold(run, '~1 min', '2 calls · $0.42')).toContain('Claude Code · Opus 5.6 · Through Nexus · ~1 min · 2 calls · $0.42')
})
