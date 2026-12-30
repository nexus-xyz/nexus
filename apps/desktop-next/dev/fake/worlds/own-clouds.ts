import type { World } from '../world'
import day from './default'

/**
 * The day, on a Gateway that offers boat.dev and Daytona. The organization's boat.dev is not connected yet; its Daytona
 * is, and still has a machine. The person can connect their own Daytona; their own boat.dev is not offered yet.
 */
export default { ...day, rest: { ownClouds: { boat: {}, daytona: { connected: true, image: 'nexus-agent:2026.12', region: 'us', machines: 1 }, me: { daytona: {} } } } } satisfies World
