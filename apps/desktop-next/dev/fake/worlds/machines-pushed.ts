import { type World } from '../world'
import world from './default'

// An ordinary day, on a cloud server that pushes the machines.

export default { ...world, pushesMachines: true } satisfies World
