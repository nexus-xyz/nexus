import { useQuery } from '@tanstack/react-query'
import { useEffect } from 'react'
import type { OrgChoice } from '@shared/rest/orgs'
import { call } from '@/services/platform'
import { switchOrg, useSignedIn } from './account'
import { failed } from './notices'
import { deviceStore } from './scope'

// The accounts a person can switch between: their own, and each organization.

export type { OrgChoice }

/** What an administrator set on this computer. */
export type OrgPolicy = { pinned?: string; switching: boolean }
export const ONE_ORG = "Your organization manages this computer, so you can't switch to another one."

const isPinned = (org: OrgChoice, policy: OrgPolicy) => policy.pinned === org.id || (!!org.slug && policy.pinned === org.slug)
/** With switching off, only the pinned organization shows. */
export const listedOrgs = (orgs: readonly OrgChoice[], policy: OrgPolicy) => orgs.filter((org) => policy.switching || isPinned(org, policy))
/** Where a sign-in that landed elsewhere must go. */
export const pinnedTarget = (orgs: readonly OrgChoice[], policy: OrgPolicy, here: string | null | undefined) => orgs.find((org) => isPinned(org, policy) && org.id !== here)?.id

export const useOrgPolicy = () => useQuery({ queryKey: ['org-policy'], queryFn: async () => (await call('app.info')).organization ?? { switching: true }, staleTime: Infinity }).data ?? { switching: true }

/** The list as it was read last, and whose it is. It is the same one in each organization, so it stays while a switch reads it again. */
const useLately = deviceStore<{ who?: string; orgs?: OrgChoice[] }>(() => ({}))

export function useOrgs() {
  const account = useSignedIn()
  const policy = useOrgPolicy()
  const who = account?.user && JSON.stringify([account.gateway, account.user])
  const read = useQuery({
    queryKey: ['orgs', account?.gateway, account?.org],
    queryFn: async () => {
      const orgs = await call('orgs.list')
      if (who) useLately.setState({ who, orgs })
      return orgs
    },
    enabled: !!account,
    placeholderData: () => (who && useLately.getState().who === who ? useLately.getState().orgs : undefined),
  })
  return { data: read.data && listedOrgs(read.data, policy), error: read.error, isPending: read.isPending, switching: policy.switching, again: () => void read.refetch() }
}

/** Moves to the organization this computer is for, after a sign-in that landed elsewhere. */
export function useStayPinned() {
  const account = useSignedIn()
  const policy = useOrgPolicy()
  const all = useQuery({ queryKey: ['orgs', account?.gateway, account?.org], queryFn: () => call('orgs.list'), enabled: !!account && !!policy.pinned }).data
  const to = account && all && pinnedTarget(all, policy, account.org)
  useEffect(() => void (to && pickOrg(to)), [to])
}

/** How often an open menu reads again how many agents work in each organization. */
export const LIVE_RUNS_MS = 5_000
/** How many of the person's agents work on this computer in each of their organizations, by its slug or id
 *  (`local.liveRuns`). Only for a menu that shows it: it reads while it is there. Another person's are never kept. */
export function useLiveRuns(): Record<string, number> | undefined {
  const account = useSignedIn()
  return useQuery({ queryKey: ['live-runs', account?.gateway, account?.user], queryFn: () => call('local.liveRuns'), enabled: !!account?.user, refetchInterval: LIVE_RUNS_MS, staleTime: 0, gcTime: 0 }).data
}
/** "2 running" beside an organization other than `here` where agents of the person work. */
export function runningIn(org: OrgChoice, runs: Record<string, number> | undefined, here: string | null | undefined): string | undefined {
  if (!runs || org.id === here) return undefined
  const count = (org.slug ? runs[org.slug] : undefined) ?? runs[org.id] ?? 0
  return count > 0 ? `${count} running` : undefined
}

export const orgName = (org: OrgChoice) => (org.personal ? 'Personal' : org.name)
/** A row's second line, as the web's: "Just you", else the organization's address name and the person's role. */
export const orgMeta = (org: OrgChoice) => (org.personal ? 'Just you' : [org.slug ?? org.id, org.role].filter(Boolean).join(' · '))

/** Where the app is moving to now. Meanwhile another pick does nothing. */
export const useMovingTo = deviceStore<{ org?: string }>(() => ({}))
/** The organization a menu marks: the one the app moves to, from the pick on, else the one it is in. */
export const useMarkedOrg = (here: string | null | undefined) => useMovingTo((s) => s.org) ?? here
export function pickOrg(org: string) {
  if (useMovingTo.getState().org) return
  useMovingTo.setState({ org })
  void switchOrg(org)
    .catch(failed("Couldn't switch organization"))
    .finally(() => useMovingTo.setState({ org: undefined }))
}
