import type { World } from '../world'
import many from './nexus-many'

// Nexus keeps its sessions, and the person archived one. It goes by the service's own id since.

const { nexus } = many.rest
const talks = nexus.talks.map((talk) => (talk.id === 'c-trip' ? { ...talk, id: 'conv_trip', archived: true } : talk))
export default { ...many, rest: { ...many.rest, nexus: { ...nexus, talks } } } satisfies World
