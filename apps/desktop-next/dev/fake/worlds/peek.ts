import { ago, START } from '../data'
import type { World } from '../world'
import chat from './conversation'

const PULL = 'https://github.com/acme/website/pull/42'

/** A session whose hover card is full: work it waits on, a dev server, a wake-up, a branch and a pull request. */
export default {
  ...chat,
  local: {
    ...chat.local,
    sessions: chat.local.sessions.map((one) =>
      one.row.id === 'cs_left'
        ? {
            ...one,
            row: {
              ...one.row,
              background: {
                waits: true,
                waiting: 2,
                running: 1,
                sessions: [],
                work: [
                  { kind: 'agent', title: 'Read the release notes', startedAt: ago(4), waits: true },
                  { kind: 'shell', title: 'gh pr checks 42 --watch', startedAt: ago(2), waits: true },
                  { kind: 'shell', title: 'npm run dev', startedAt: ago(30), waits: false },
                ],
              },
              wake: { at: new Date(START + 18 * 60_000).toISOString(), setAt: ago(1), reason: 'watching CI run' },
              details: { status: 'idle' as const, provider: 'subscription:claude:own', costUsd: 0, pullRequest: PULL, pullRequests: [PULL], worktree: { branch: 'fix/release-script', base: 'origin/main' } },
            },
          }
        : one,
    ),
  },
} satisfies World
