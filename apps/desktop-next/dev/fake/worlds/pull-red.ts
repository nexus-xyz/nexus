import type { World } from '../world'
import bench from './workbench'

// The watch looks only at sessions of the last three days, by the real clock.
const updatedAt = new Date().toISOString()

/** The engine names the session's pull request, whose check failed and which has changes requested: the app's watch reads it. */
export default {
  ...bench,
  local: {
    ...bench.local,
    sessions: bench.local.sessions.map((one) => (one.row.id === 'cs_bench' ? { ...one, row: { ...one.row, updatedAt, details: { status: 'idle' as const, provider: 'subscription:claude:own', costUsd: 0, pullRequests: ['https://github.com/acme/website/pull/12'], pullRequest: 'https://github.com/acme/website/pull/12' } } } : one)),
  },
} satisfies World
