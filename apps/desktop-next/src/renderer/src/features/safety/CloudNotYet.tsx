import { Suspense } from 'react'
import { useSignedIn } from '@/models/account'
import { useCloudOff } from '@/models/connection'
import { part } from '@/models/registry'

const Said = part<{ look: 'line' | 'row'; notYet: string }>(() => import('./CloudNotYetSaid').then((m) => m.CloudNotYetSaid))

/** No session can start in Nexus's cloud from here yet: under "Cloud" in a menu of places. Undefined: they can. */
export const useCloudNotYet = (): string | undefined => {
  const signedIn = useSignedIn() !== null
  const { off, org } = useCloudOff()
  return !signedIn ? undefined : org ? 'Not available for this organization yet' : off ? 'Not available yet' : undefined
}

/** Says it where the person looks for the cloud. What it says is seldom needed, so it is not in the first load. */
export function CloudNotYet({ look }: { look: 'line' | 'row' }) {
  const notYet = useCloudNotYet()
  return (
    notYet && (
      <Suspense>
        <Said look={look} notYet={notYet} />
      </Suspense>
    )
  )
}
