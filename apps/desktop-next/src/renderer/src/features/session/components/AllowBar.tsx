import { Suspense } from 'react'
import { part } from '@/models/registry'
import { useLive } from '@/models/sessions'
import { useSessionLogin } from '../login'
import { isSignIn } from '../prompts'

// The plans' screens come with it, and few sessions need them.
const AllowPlan = part(() => import('./AllowPlan').then((m) => m.AllowPlan))

/** The session runs on a plan that this device may not use yet. */
export function AllowBar({ session }: { session: string }) {
  const login = useSessionLogin(session)
  // Its card asks for the same, over the message box.
  const asked = useLive(session, (s) => s.prompts.some(isSignIn))
  return (
    login &&
    !asked && (
      <Suspense fallback={null}>
        <AllowPlan />
      </Suspense>
    )
  )
}
