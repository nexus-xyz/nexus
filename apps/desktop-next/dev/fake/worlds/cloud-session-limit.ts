import type { World } from '../world'
import base from './cloud-session-login'

/** As cloud-session-login, and the session on a login that can change reached the limit of its plan. */
export default {
  ...base,
  cloud: {
    ...base.cloud,
    sessions: base.cloud.sessions.map((one) => (one.row.id === 'cs_docs' ? { ...one, row: { ...one.row, limited: { resetsAt: new Date(Date.now() + 2.4 * 3_600_000).toISOString(), scheduled: false } } } : one)),
  },
} satisfies World
