import { CodeXml, X } from 'lucide-react'
import type { ReactNode } from 'react'
import { Chip } from '@/features/composer'
import { enterIde, toggleIdeSession, useIsIde } from '@/models/ide'
import { hasFiles } from '@/models/workbench/files'
import { placeOfProject, useHomeProject } from '@/models/workbench/place'
import { IconButton, ViewBar } from '@/ui'
import { IdeChip, SessionChip } from './Chips'

// The IDE of a project before its first session: the same buttons as in a session's bar, without a session.

export const ProjectButtons = ({ place }: { place: string }) => (
  <div className="flex shrink-0 items-center gap-1">
    <IdeChip session={place} />
    <SessionChip session={place} />
  </div>
)

/** The bar of New session. */
export function ProjectChips({ end }: { /** On a phone: what stands there in the place of the editor's button, which the message box then has. */ end?: ReactNode }) {
  const project = useHomeProject((s) => s.project?.id)
  const place = project && placeOfProject(project)
  const ide = useIsIde(place)
  if (!ide)
    return (
      <ViewBar className="relative">
        <span className="flex-1" />
        {end || (place && <ProjectButtons place={place} />)}
      </ViewBar>
    )
  return (
    <div className="relative flex h-head shrink-0 items-center border-b border-border pr-2 pl-3">
      <h2 className="min-w-0 flex-1 truncate text-sm font-medium">New session</h2>
      <IconButton size="sm" icon={X} label="Hide the session" onClick={toggleIdeSession} />
    </div>
  )
}

/** The same way to the files and the editor, as a choice of the message box on a phone. */
export function OpenEditor() {
  const project = useHomeProject((s) => s.project?.id)
  const place = project && placeOfProject(project)
  return place && hasFiles(place) ? <Chip icon={CodeXml} onClick={() => enterIde(place)}>Open the editor</Chip> : null
}
