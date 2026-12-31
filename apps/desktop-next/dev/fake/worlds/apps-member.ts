import type { World } from '../world'
import apps from './apps'

// A member, who sees their own apps and sets no cap above $10.

export default { ...apps, rest: { ...apps.rest, org: { id: 'org_beta' }, apps: apps.rest.apps.slice(0, 1) } } satisfies World
