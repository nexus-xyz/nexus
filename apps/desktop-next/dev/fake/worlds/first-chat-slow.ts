import type { World } from '../world'
import chat from './first-chat'

/** Nexus takes its time, so a test sees it read. */
export default { ...chat, pace: 4 } satisfies World
