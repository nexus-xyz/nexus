import { start, type World } from '../world'
import day from './default'

// The server refuses to start a session in the first project.

export default { ...day, local: { ...day.local, start: start([]) } } satisfies World
