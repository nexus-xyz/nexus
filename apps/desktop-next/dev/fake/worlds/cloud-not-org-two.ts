import type { World } from '../world'
import day from './default'

/** As cloud-not-org, for somebody with one other organization, and no project on this computer. */
export default {
  ...day,
  coreOrgs: { of: ['org_acme'] },
  local: { ...day.local, projects: [], sessions: [] },
  rest: {
    orgs: [
      { id: 'org_sam', slug: 'sam', name: 'Sam Example', kind: 'personal', role: 'owner' },
      { id: 'org_acme', slug: 'acme', name: 'Acme', kind: 'company', role: 'member' },
    ],
  },
} satisfies World
