import { FolderGit2, GitBranch } from 'lucide-react'
import { Chip } from '@/features/composer'
import { openTool } from '@/models/pane'
import { Tooltip } from '@/ui'

/** A branch in the tray of a session's message box. A press shows what the session changed there. */
export function Branch({ session, name, own }: { session: string; name: string | null | undefined; own?: boolean }) {
  if (!name) return null
  return (
    <Tooltip label={own ? 'Works in a separate folder, on this branch' : 'Works in the project’s folder, on this branch'}>
      <Chip spare icon={own ? FolderGit2 : GitBranch} aria-label={`Branch ${name}`} onClick={() => openTool(session, 'changes')}>
        {name}
      </Chip>
    </Tooltip>
  )
}
