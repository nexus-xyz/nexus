import { useQuery } from '@tanstack/react-query'
import { useCopy } from '@/models/copies'
import type { ListedProject } from '@/models/sessions/join'
import { call } from '@/services/platform'
import { Button } from '@/ui'

export function ChooseCopy({ project, folders }: { project: string; folders: ListedProject[] }) {
  const paths = useQuery({ queryKey: ['project-folders', folders.map(({ id }) => id).join()], queryFn: () => call('local.projectFolders'), retry: false }).data
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2">
      {folders.map(({ id, name }) => (
        <Button key={id} size="sm" onClick={() => useCopy.put(project, id)}>Use {paths?.[id] || name}</Button>
      ))}
    </div>
  )
}
