import type { World } from '../world'
import plans from './cloud-plans'

const device = (id: string, name: string | null, app: string | null, day: string, sessions: { id: string; title: string | null }[] = []) => ({ id, name, app, signedInAt: `2026-12-${day}T09:00:00Z`, allowedAt: `2026-12-${day}T09:02:00Z`, sessions })

/** As cloud-plans, on three devices that the person allowed. One started two sessions, and the second is the one that asks. */
export default {
  ...plans,
  rest: {
    ...plans.rest,
    planLogins: {
      ...plans.rest.planLogins,
      devices: [
        device('tok_1', 'Studio Mac', 'Nexus for Mac', '18', [{ id: 'cs_docs', title: 'Shorten the quick start' }, { id: 'cs_deploy', title: null }]),
        { ...device('tok_2', 'Travel laptop', 'Nexus for Windows', '20'), thisDevice: true },
        device('tok_3', null, 'Nexus for Linux', '21'),
      ],
      sessions: { cs_docs: { loginId: 'device', canChange: false } },
    },
  },
} satisfies World
