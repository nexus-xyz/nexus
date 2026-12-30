import { hosted } from '../routes/apps'
import type { World } from '../world'
import base from './default'

// An organization with apps that Nexus hosts, in each state.

export default {
  ...base,
  rest: {
    features: { bots: true, agentSessionAudit: true, apps: true },
    apps: [
      hosted('app_docs', 'docs'),
      hosted('app_shop', 'shop', { monthSpendUsd: '10.02', cost30d: '11.9', pausedReason: 'cap' }),
      hosted('app_menu', 'bakery-menu', { state: 'BUILDING', costToDate: null, cost30d: null, costUpdatedAt: null, monthSpendUsd: '0' }),
      hosted('app_blog', 'blog', { pauseAt: new Date(Date.now() + 3 * 86_400_000).toISOString() }),
      hosted('app_old', 'old-landing', { state: 'ERROR' }),
      hosted('app_new', 'first-try', { url: null, state: null, deployedAt: null, costToDate: null, cost30d: null, costUpdatedAt: null, monthSpendUsd: '0' }),
    ],
  },
} satisfies World
