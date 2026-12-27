import type { Routes } from '../routes'

// What the real engine asks Gateway for when it starts sessions (`npm run core:check`). No agent talks to a model
// here: `fake-claude` answers by itself.
export default {
  'GET /v1/auth/whoami': () => ({ kind: 'person', userId: 'u_sam', user: { id: 'u_sam', name: 'Sam Example' }, tenant: { id: 'org_acme', slug: 'acme', name: 'Acme' } }),
  'POST /v1/agents/check': () => ({ allowed: true, model: 'anthropic/claude-opus-5.5', providerModel: 'claude-opus-5-5' }),
  'GET /v1/agents/sessions': ({ query }) => {
    const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString()
    const sessions = [
        { id: 'cs_login', agent: 'claude', model: 'claude-opus-5-6', via: 'nexus', access: 'byok', person: 'Ana Lima', userId: 'u_ana', cwd: '~/work/app', startedAt: ago(18), status: 'running' },
        { id: 'cs_docs', agent: 'codex', model: 'gpt-5-codex', via: 'subscription', person: 'Sam Example', startedAt: ago(74), status: 'running', usage: { calls: 7, inputTokens: 48_000, outputTokens: 2_100, estimatedCostUsd: 1.2 } },
        { id: 'cs_old', agent: 'claude', model: 'claude-sonnet-5-6', via: 'nexus', access: 'byok', person: 'Kim Park', userId: 'u_kim', agentSessionId: '0b1c-2d3e', startedAt: ago(130), endedAt: ago(121), durationMs: 540_000, status: 'succeeded' },
        { id: 'cs_bad', agent: 'opencode', model: 'claude-opus-5-6', via: 'nexus', access: 'byok', person: 'Ana Lima', startedAt: ago(300), endedAt: ago(299), durationMs: 42_000, status: 'failed' },
    ]
    // Gateway's page: what each took from the budget, and the totals of all.
    return {
      running: 2,
      sessions: sessions.filter((s) => !query.get('status') || s.status === query.get('status')).map((s) => ({ ...s, spend: s.via === 'nexus' ? { calls: 12, usd: 0.84 } : { calls: 0, usd: 0 } })),
      nextCursor: null,
      totals: { sessions: 4, calls: 36, costUsd: '2.520000', planSessions: 1, planReported: 1, planEstimatedUsd: '1.200000', planUnpricedCalls: 0 },
    }
  },
  'POST /v1/agents/sessions': () => ({ id: 'ses_1' }),
  'POST /v1/agents/sessions/:id/token': () => ({ token: 'nxa_fake' }),
  'POST /v1/agents/sessions/:id/end': () => ({}),
} satisfies Routes
