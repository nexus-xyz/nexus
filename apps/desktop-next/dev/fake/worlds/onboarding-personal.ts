import type { World } from '../world'
import onboarding from './onboarding'

export default {
  ...onboarding,
  cloud: { orgs: [{ id: 'org_sam', name: 'Sam Example', handle: 'sam' }] },
  rest: { ...onboarding.rest, orgs: [{ id: 'org_sam', slug: 'sam', name: 'Sam Example', kind: 'personal', role: 'owner' }] },
} satisfies World
