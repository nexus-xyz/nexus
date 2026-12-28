import { useQuery } from '@tanstack/react-query'
import type { CloudChoices } from '@shared/rest/no-project'
import { useScopeEpoch } from '@/models/scope'
import { core } from '@/services/core'
import { call } from '@/services/platform'

/** What the person picked for a new session. Absent: as the server does on its own. */
export interface Picked {
  model?: string
  team?: string
  webSearch?: boolean
}

export interface Offered extends CloudChoices {
  /** The server takes a team and web search with a message. */
  settings: boolean
}

export function useCloudChoices(): Offered | undefined {
  const epoch = useScopeEpoch()
  const choices = useQuery({ queryKey: ['cloud-choices', epoch], staleTime: 30_000, queryFn: () => call('noProject.choices') }).data
  return choices && { ...choices, settings: core('cloud').hello()?.features?.includes('chatSettings') ?? false }
}

/** What goes with a message: only what the server takes, and web search as the organization has it unless the person said no. */
export function sentWith(picked: Picked, offered: Offered | undefined): { team?: string; webSearch?: boolean } {
  if (!offered?.settings) return {}
  const team = picked.team ?? offered.defaultTeam
  return { ...(team && offered.teams.some(({ slug }) => slug === team) && { team }), webSearch: offered.webSearch && (picked.webSearch ?? true) }
}
