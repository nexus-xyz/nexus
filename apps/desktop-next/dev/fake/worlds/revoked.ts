import type { World } from '../world'
import day from './default'

// A version of the app that Nexus withdrew.

export default { ...day, rest: { revoked: 'This version of Nexus has a security problem. Update to 1.4.2 or later.' } } satisfies World
