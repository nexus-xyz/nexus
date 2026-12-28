import { useQuery } from '@tanstack/react-query'
import type { CloudChoices } from '@shared/rest/no-project'
import { useScopeEpoch } from '@/models/scope'
import { core } from '@/services/core'
import { call } from '@/services/platform'

export interface Offered extends CloudChoices {
  /** The server takes a team and web search with a message. */
  settings: boolean
}

export function useCloudChoices(): Offered | undefined {
  const epoch = useScopeEpoch()
  const choices = useQuery({ queryKey: ['cloud-choices', epoch], staleTime: 30_000, queryFn: () => call('noProject.choices') }).data
  return choices && { ...choices, settings: core('cloud').hello()?.features?.includes('chatSettings') ?? false }
}

/** What goes with a message: only what the server takes. The model decides by itself when to search the web, where the organization has it. */
export function sentWith(offered: Offered | undefined): { team?: string; webSearch?: boolean } {
  if (!offered?.settings) return {}
  return { ...(offered.defaultTeam && { team: offered.defaultTeam }), webSearch: offered.webSearch }
}
