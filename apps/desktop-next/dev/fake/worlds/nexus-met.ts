import type { World } from '../world'
import nexus from './nexus'

// Nexus with the least that it can do, for somebody who was greeted before.

export default { ...nexus, rest: { ...nexus.rest, nexus: { ...nexus.rest.nexus, greeted: true } } } satisfies World
