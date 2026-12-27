import { Suspense } from 'react'
import { part } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'

const MachinePlan = part(() => import('./MachinePlan').then((m) => m.MachinePlan))

/** Only a cloud session has a machine that needs a plan, so no other session loads this. */
export function OnMachine({ session }: { session: string }) {
  const row = useSessionRow(session)
  return row?.where.kind === 'cloud' && !row.archived ? (
    <Suspense fallback={null}>
      <MachinePlan session={session} />
    </Suspense>
  ) : null
}
