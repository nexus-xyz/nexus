import type { Ran } from '@/models/workbench/run'
import type { Pull } from './gh'

/**
 * Runs a merge. One with no clear end (the connection dropped, or it took too long) may have gone through: the pull
 * request is read before it is called a failure.
 */
export async function settle(run: () => Promise<Ran>, read: () => Promise<Pull>): Promise<void> {
  const ran = await run().catch((error: Error) => error)
  if (!(ran instanceof Error)) {
    if (ran.code === 0) return
    // It ran to its end and said no.
    if (ran.code !== null) throw new Error(ran.output || 'GitHub rejected the merge.')
  }
  if ((await read().catch(() => undefined))?.state === 'merged') return
  throw ran instanceof Error ? ran : new Error(ran.output || "The merge didn't finish.")
}
