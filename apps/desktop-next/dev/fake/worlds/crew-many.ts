import { session } from '../data'
import type { World } from '../world'
import crew from './crew'

// Enough agents to overflow the fitted map, with a finished branch that folds into one card.
const checks = Array.from({ length: 48 }, (_, i) => session(`cs_check_${i}`, `Check route ${i + 1}`, { project: 'pr_app', parent: 'cs_lead', minutes: 1 }))
const nested = session('cs_copy', 'Review the invitation copy', { project: 'pr_app', parent: 'cs_check_1' })

export default {
  ...crew,
  local: { ...crew.local, sessions: [...crew.local.sessions, nested, ...checks] },
} satisfies World
