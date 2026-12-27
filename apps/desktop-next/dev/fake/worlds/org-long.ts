import type { World } from '../world'
import usual from './default'

/** Organizations with long names. */
export default {
  ...usual,
  rest: {
    orgs: [
      { id: 'org_long', slug: 'northwind', name: 'Northwind Traders International Holdings', kind: 'company', role: 'admin' },
      { id: 'org_acme', slug: 'acme', name: 'Acme', kind: 'company', role: 'owner' },
      { id: 'org_sam', slug: 'sam', name: 'Sam Example', kind: 'personal', role: 'owner' },
    ],
  },
} satisfies World
