import type { World } from '../world'
import merge from './merge'

// The same with an engine from before `mergeBack`: the app shows the commands to run.
export default { ...merge, lacks: ['mergeBack'] } satisfies World
