import type { World } from '../world'

// The first day: signed in, and nothing else.
export default { cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] }, local: {} } satisfies World
