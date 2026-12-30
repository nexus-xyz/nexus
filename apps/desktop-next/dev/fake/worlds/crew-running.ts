import { running } from '../data'
import type { World } from '../world'
import crew from './crew'

// The lead keeps working while the person looks at the agents.
const sessions = crew.local.sessions.map((one) => (one.row.id === 'cs_lead' ? { ...one, events: [...one.events, ...running('Check the result.')] } : one))
export default {
  ...crew,
  local: { ...crew.local, sessions },
} satisfies World
