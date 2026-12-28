import type { World } from '../world'
import slow from './slow-start'

// The same slow cloud, as it will be: what waited in a session that failed stays in its queue, held by the server.

export default { ...slow, keepsWaiting: true } satisfies World
