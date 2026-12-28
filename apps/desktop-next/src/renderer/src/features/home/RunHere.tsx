import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import { useLists } from '@/models/sessions'
import { Button } from '@/ui'
import { folderFor } from './start'

/** The way on for a project of the cloud that cannot start there now: its folder on this computer, when there is one.
 *  The message stays in the box, and the person sends it. */
export function RunHere({ project, onPick }: { project: string; onPick(id: string): void }) {
  const repos = useQuery({ queryKey: ['project', project], queryFn: () => call('projects.get', { project }), retry: false, staleTime: 60_000 }).data?.repos
  const here = useLists((s) => folderFor(repos ?? [], s.projects))
  if (!here) return null
  return (
    <Button size="sm" variant="ghost" title={`Uses the folder of “${here.name}”.`} onClick={() => onPick(here.id)}>
      Run on this computer
    </Button>
  )
}
