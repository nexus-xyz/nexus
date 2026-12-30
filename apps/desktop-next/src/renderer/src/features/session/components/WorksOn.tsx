import { FolderGit2, GitBranch } from 'lucide-react'
import { Chip } from '@/features/composer'
import { openTool } from '@/models/pane'
import { useServerOf, useSessionRow } from '@/models/sessions'
import { useGit } from '@/models/workbench/changes'
import { Tooltip } from '@/ui'

/** The branch that a session works on, in the tray of its message box. A press shows what it changed there. */
export function WorksOn({ session }: { session: string }) {
  const worktree = useSessionRow(session)?.details?.worktree
  const server = useServerOf(session)
  if (worktree) return worktree.removed ? null : <Branch session={session} name={worktree.branch} own />
  // A machine in the cloud is not woken to ask it.
  return server === 'local' ? <Read session={session} /> : null
}

const Read = ({ session }: { session: string }) => <Branch session={session} name={useGit(session).data?.branch} />

function Branch({ session, name, own }: { session: string; name: string | null | undefined; own?: boolean }) {
  if (!name) return null
  return (
    <Tooltip label={`${name} · ${own ? 'Works in a separate folder' : 'Works in the project’s folder'}`}>
      <Chip spare title={undefined} icon={own ? FolderGit2 : GitBranch} aria-label={`Branch ${name}`} onClick={() => openTool(session, 'changes')}>
        {name}
      </Chip>
    </Tooltip>
  )
}
