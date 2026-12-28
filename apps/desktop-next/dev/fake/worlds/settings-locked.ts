import type { World } from '../world'
import usual from './default'
import { nexus } from './nexus'

/** An admin locked Nexus's memory, the conversations of other coding agents for everybody, and error reports. */
export default {
  ...usual,
  rest: { nexus, orgSettings: { chatRetentionDays: 90, personalLocks: [{ setting: 'personalMemory', value: false, lockedBy: { userId: 'u_ana', name: 'Ana Souza' } }, { setting: 'localSessions', value: false, lockedBy: { userId: 'u_ana', name: 'Ana Souza' } }, { setting: 'crashReports', value: false, lockedBy: { userId: 'u_ana', name: 'Ana Souza' } }] } },
} satisfies World
