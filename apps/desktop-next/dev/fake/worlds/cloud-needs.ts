import type { World } from '../world'
import plan from './cloud-plan'

/** The first cloud session of somebody whose team has everything: neither their GitHub account nor their Claude plan is
 *  connected. What the app opens in their browser they approve after a moment. */
export default {
  ...plan,
  approves: 2_500,
  rest: {
    ...plan.rest,
    connections: [
      { connector: 'linear', account: 'a1', identity: 'sam@example.com', scope: 'user', status: 'active' },
      { connector: 'github', account: 'o1', identity: 'acme-bot', scope: 'org', status: 'active' },
    ],
  },
} satisfies World
