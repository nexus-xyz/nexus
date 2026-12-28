import { NexusItems } from '@/features/nexus'
import { loadPart, part } from '@/models/registry'

export { Held, keepRows, useHeldRows } from './Held'

/** Once the start is done, or after two seconds of a busy one: what the person sees first never waits for this. */
const started = () => new Promise<void>((resolve) => void requestIdleCallback(() => resolve(), { timeout: 2000 }))

/** The sidebar's group. It loads after the sessions are drawn, and only where bots are on. */
export const BotsGroup = part(async () => {
  await started()
  // With the menu of its first row, which opens in one frame.
  const [group] = await Promise.all([import('./sidebar/BotsGroup'), loadPart(NexusItems)])
  return group.BotsGroup
})
export const NexusFound = part(async () => {
  const [row] = await Promise.all([import('./sidebar/NexusRow'), loadPart(NexusItems)])
  return row.NexusFound
})
