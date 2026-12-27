import { part } from '@/models/registry'

// Only for a session with Nexus, so none of it is in the first load.
export const NexusModel = part(() => import('./Model').then((m) => m.NexusModel))
export const NexusModelChip = part(() => import('./Model').then((m) => m.NexusModelChip))
/** The menu of its row under "Bots". */
export const NexusItems = part(() => import('./NexusItems').then((m) => m.NexusItems))
