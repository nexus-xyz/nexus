import { useQuery, type UseQueryResult } from '@tanstack/react-query'
import { useSignedIn } from '@/models/account'
import { useEngineSettings, useOffered } from '@/models/engineSettings'
import { call } from '@/services/platform'
import { useDesktopData } from './data'

/** What counts: the organization's lock with a value, else the person's own choice. */
export const inEffect = (own: boolean, lock?: { on?: boolean }) => lock?.on ?? own

/**
 * Whether Nexus shows the conversations of other coding agents. `on` is undefined until it is known, and nothing is read
 * from the disk before. An organization that cannot be asked locks nothing.
 */
export function useHistorySetting() {
  const signedIn = !!useSignedIn()
  const offered = useOffered('engineSettings')
  const kept = useEngineSettings()
  const file = useDesktopData()
  const org = useQuery({ queryKey: ['org'], queryFn: () => call('org.settings'), enabled: signedIn, retry: false })
  const own = offered ? kept.data?.localHistory : file.data?.historyOn
  const lock = signedIn ? org.data?.historyLock : undefined
  const asked = !signedIn || !org.isPending
  return { on: own === undefined || !asked ? undefined : inEffect(own, lock), lock: lock && `Locked by ${lock.by}`, canChange: !!offered, older: offered === false, query: (offered ? kept : file) as UseQueryResult<unknown> }
}
