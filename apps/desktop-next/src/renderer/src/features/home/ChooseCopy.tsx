import { useLists } from '@/models/sessions'
import { inUse } from './copyStatus'
import { useQuery } from '@tanstack/react-query'
import { useCopy } from '@/models/copies'
import type { ListedProject } from '@/models/sessions/join'
import { call } from '@/services/platform'
import { Button } from '@/ui'

export function ChooseCopy({ project, name, folders }: { name: string; project: string; folders: ListedProject[] }) {
  const paths = useQuery({ queryKey: ['project-folders', folders.map(({ id }) => id).join()], queryFn: () => call('local.projectFolders'), retry: false }).data
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2">
      <p className="w-full text-sm text-muted-foreground">Which folder should {name} use on this computer?</p>
      {folders.map(({ id, name }) => (
        <Button key={id} size="sm" className="max-w-full" onClick={() => useCopy.put(project, id)}>
          <span className="truncate [direction:rtl]"><bdi dir="ltr">{paths?.[id] || name}</bdi></span>
        </Button>
      ))}
    </div>
  )
}

export function WorktreeOffer({ folder, choose }: { folder: string; choose(): void }) {
  const busy = useLists((s) => inUse(s.sessions.values(), folder))
  return busy ? <div className="mt-2 flex flex-wrap items-center gap-2 px-3 text-sm text-muted-foreground">
    Another session is working in this folder.
    <Button size="sm" variant="ghost" onClick={choose}>Use a new worktree</Button>
  </div> : null
}
