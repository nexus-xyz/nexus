import { useQuery, useQueryClient } from '@tanstack/react-query'
import type { TeamSession } from '@shared/rest/team'
import { useSignedIn } from '@/models/account'
import { failed } from '@/models/notices'
import { useOrgs } from '@/models/orgs'
import { agentName } from '@/lib/format'
import { call } from '@/services/platform'

// Watching a teammate's sessions (GPUI's team_following.rs). Only where the organization turned it on.

function useOrg() {
  const account = useSignedIn()
  const org = useOrgs().data?.find(({ id }) => id === account?.org)
  return org && !org.personal ? org.id : undefined
}

export function useWatching(): boolean {
  const org = useOrg()
  return useQuery({ queryKey: ['team-watching', org], enabled: !!org, staleTime: 60_000, retry: false, queryFn: () => call('team.watching') }).data === true
}

export function useFollowing(on: boolean) {
  const org = useOrg()
  return useQuery({ queryKey: ['team-following', org], enabled: on && !!org, refetchInterval: 60_000, retry: false, queryFn: () => call('team.following') })
}

export function useFollow() {
  const client = useQueryClient()
  return (id: string, on: boolean) =>
    call('team.follow', { id, on })
      .then(() => client.invalidateQueries({ queryKey: ['team-following'] }))
      .catch(failed("Couldn't change what you follow. Try again."))
}

/** "Claude Code, running": the agent, and whether it works now. */
export const sessionLine = ({ agent, status }: TeamSession) => `${agent ? agentName(agent) : 'Agent'}${status === 'running' ? ', running' : ''}`
