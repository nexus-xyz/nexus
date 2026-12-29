import type { FakeBots } from '../routes/bots'
import type { World } from '../world'
import bots from './bots'

// A server where a bot proposes its own setup from what it is told, and one proposal that is out of date.

const was = bots.rest.bots as FakeBots
export default {
  ...bots,
  rest: {
    ...bots.rest,
    features: { bots: true, botSetup: true, agentSessionAudit: true },
    bots: {
      ...was,
      setups: { bot_docs: [{ id: 'bsp_old', runId: 'brun_d1', state: 'open', outdated: true, change: { addTriggers: [{ kind: 'github', prompt: 'Check the pages it touches.', filter: { kind: 'push', ref: 'refs/heads/main', repo: 'acme/docs' } }] } }] },
      next: {
        instructions: 'Each weekday morning, read the last day of #engineering. Write a short summary: what was decided, what is blocked, and who waits for an answer. Post it here.',
        projects: ['pr_docs'],
        addTriggers: [{ kind: 'time', prompt: 'Sum up the last day of #engineering.', schedule: { cron: '0 9 * * 1-5' } }],
        connect: ['slack'],
      },
    } satisfies FakeBots,
  },
} satisfies World
