import { useEffect, useState } from 'react'
import type * as stopped from './stopped'
import { loadAgain } from '@/lib/whenLoaded'
import { ahead } from '@/models/registry'

type Stopped = typeof stopped
let here: Stopped | undefined
const load = () => loadAgain(() => import('./stopped')).then((module) => (here = module))
// Fetched while the app is idle, so a failed turn is mostly all there in its first frame.
ahead(load)

/**
 * The words and the line of a refusal, for a row that failed (`wanted`). While `loading`, draw nothing, so that the row
 * comes in as one piece. One that does not come leaves `stopped` undefined: the row then says what the agent said.
 */
export function useStopped(wanted: boolean): { stopped?: Stopped; loading: boolean } {
  const [failed, setFailed] = useState(false)
  const [, setCame] = useState(false)
  useEffect(() => {
    if (wanted && !here) void load().then(() => setCame(true), () => setFailed(true))
  }, [wanted])
  return { stopped: here, loading: wanted && !here && !failed }
}
