import { useQuery } from '@tanstack/react-query'
import { call, platform } from '@/services/platform'

/** What a yes to this folder would turn on for `agent`, while nobody has answered. */
export function useTurnsOn(project: string, agent: string): string | undefined {
  const folder = useQuery({ queryKey: ['folder', project], queryFn: () => call('local.folder', { project }), enabled: platform().has.localEngine, retry: false }).data
  return folder && folder.trusted === null ? folder.turnsOn[agent] : undefined
}
