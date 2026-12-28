import type { World } from '../world'
import usual from './default'

/** The person is in one organization, and nothing else is there to go to. */
export default { ...usual, rest: { orgs: [{ id: 'org_acme', slug: 'acme', name: 'Acme', kind: 'company', role: 'owner' }] } } satisfies World
