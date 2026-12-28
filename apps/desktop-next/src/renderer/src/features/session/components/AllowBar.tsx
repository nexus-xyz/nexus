import { Suspense } from 'react'
import { part } from '@/models/registry'
import { useSessionLogin } from '../login'

// The plans' screens come with it, and few sessions need them.
const AllowPlan = part(() => import('./AllowPlan').then((m) => m.AllowPlan))

/** The session runs on a plan that this device may not use yet. */
export function AllowBar({ session }: { session: string }) {
  return (
    useSessionLogin(session) && (
      <Suspense fallback={null}>
        <AllowPlan />
      </Suspense>
    )
  )
}
