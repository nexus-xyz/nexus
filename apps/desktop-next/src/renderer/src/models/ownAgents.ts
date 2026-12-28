import { useQuery } from '@tanstack/react-query'
import { useEffect } from 'react'
import { platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { ask } from './change'
import { useOffered } from './engineSettings'

// The person's own agents: programs on this computer that speak ACP (the `customAgents` feature). A session's agent
// proposes one, and it runs only after the person saw all of it and said yes. The background service of this computer
// alone has them, and only for an app that says it shows reviews (services/core.ts). It pushes no change of the list.

const KEY = ['own-agents']
/** What a session's row, and a pick in New session, call such an agent. */
export const OWN = 'acp'

const read = () => ask('local', 'listCustomAgents', {})
/** The approved ones. Undefined while nobody can say. `on`: false asks nothing. */
export function useOwnAgents(on = true) {
  const offered = !!useOffered('customAgents')
  return useQuery({ queryKey: KEY, queryFn: read, enabled: on && offered && platform().has.localEngine, retry: false, staleTime: 5_000, refetchOnWindowFocus: 'always' })
}
export const readAgain = () => queryClient.invalidateQueries({ queryKey: KEY })

/** Whether the agent of a session was removed: the session is there to read. */
export function useOwnAgentGone(id: string | undefined): boolean {
  const { data } = useOwnAgents(!!id)
  // Removed in another window or by another app: looked up again when its session opens.
  useEffect(() => void (id && readAgain()), [id])
  return !!id && !!data && !data.agents.some((one) => one.id === id)
}
