import type { World } from '../world'
import unpaid from './unpaid'

export default { ...unpaid, rest: { ...unpaid.rest, org: { id: 'org_beta' } } } satisfies World
