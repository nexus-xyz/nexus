import { useProject } from '@/models/sessions'
import { projectOfPlace } from '@/models/workbench/place'
import { ViewBar } from '@/ui'
import { ProjectButtons } from './ProjectChips'

/** Over the editor and New session. */
export function ProjectBar({ place }: { place: string }) {
  const project = useProject(projectOfPlace(place))
  return (
    <ViewBar>
      <h1 className="min-w-0 flex-1 truncate text-sm font-medium text-foreground">{project?.name}</h1>
      <ProjectButtons place={place} />
    </ViewBar>
  )
}
