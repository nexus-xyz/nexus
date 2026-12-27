import type { World } from '../world'
import slow from './slow-start'

// The same slow cloud, with a call of its own to end a start (`cancelSessionStart`).

export default { ...slow, cloudCan: ['cancelStart'] } satisfies World
