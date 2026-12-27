import type { World } from '../world'
import usual from './default'

/** The ordinary day on an engine from before it kept the person's settings: they are shown and cannot be changed. */
export default { ...usual, lacks: ['sharedMemory', 'engineSettings', 'mcpServers'] } satisfies World
