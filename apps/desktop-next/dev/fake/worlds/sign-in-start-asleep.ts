import type { World } from '../world'
import waits from './sign-in-start'

/** As sign-in-start, and nobody came for so long that the machines sleep. */
export default {
  ...waits,
  rest: { ...waits.rest, machines: waits.rest.machines.map((one) => ({ ...one, state: 'sleeping', hostOnline: false, stopReason: 'idle', sleepingSince: '2026-12-21T06:25:00Z' })) },
} satisfies World
