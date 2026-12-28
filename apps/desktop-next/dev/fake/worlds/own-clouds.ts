import type { World } from '../world'
import day from './default'

/** The day, on a Gateway that offers boat.dev and Daytona. boat.dev is not connected yet. Daytona is, and still has a machine. */
export default { ...day, rest: { ownClouds: { boat: {}, daytona: { connected: true, image: 'nexus-agent:2026.12', region: 'us', machines: 1 } } } } satisfies World
