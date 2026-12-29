import { useQuery } from '@tanstack/react-query'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { needOf, ownAccount } from './githubAccounts'

const EVERY = 3_000

/** What GitHub gives this person now. `watch`: they are in the browser, and it is read until it changes. */
export function useGithub(enabled: boolean, watch = false) {
  const access = useAccess()
  const how = { enabled: enabled && access.signedIn, retry: false, refetchInterval: watch ? EVERY : (false as const), refetchIntervalInBackground: true, refetchOnWindowFocus: 'always' as const }
  const app = useQuery({ queryKey: ['repositories'], queryFn: () => call('org.repositories'), ...how })
  const accounts = useQuery({ queryKey: ['connections', 'mine'], queryFn: () => call('connections.list'), ...how })
  const own = ownAccount(accounts.data)
  const need = app.data && accounts.data && access.known ? needOf(app.data, own, access.role !== 'member') : undefined
  // Read ahead, once there is something: the next step has its repositories at once.
  useQuery({ queryKey: ['linked-repos'], queryFn: () => call('projects.linkedRepos'), retry: false, enabled: how.enabled && !!app.data?.repositories.length })
  return { app, accounts, own, need, error: app.data ? accounts.data ? null : accounts.error : app.error }
}
