import { useQuery } from '@tanstack/react-query'
import type { Project } from '@shared/nexus-kit/protocol/types'
import { Row, Section, useSave } from '@/features/settings'
import { ask } from '@/models/change'
import { useLists } from '@/models/sessions'
import { Button, Select } from '@/ui'

const CHOICES = [
  { value: 'shared', label: 'Shared' },
  { value: 'repository', label: 'This repository only' },
  { value: 'off', label: 'Off' },
]
const HINTS: Record<string, string> = {
  shared: 'Agents save and read notes across all your projects.',
  repository: "Agents save and read only this repository's notes.",
  off: "Agents don't use shared memory.",
}

/** What the agents of each project share. */
export function ProjectMemory() {
  const projects = useLists((s) => s.projects).filter(({ server }) => server === 'local')
  if (!projects.length) return null
  return (
    <Section title="Projects" anchor="project-memory" foot="Notes that are already saved stay where they are.">
      {projects.map((project) => (
        <One key={project.id} project={project} />
      ))}
    </Section>
  )
}

function One({ project: { id, name } }: { project: Project }) {
  const read = useQuery({ queryKey: ['project', id], queryFn: () => ask('local', 'getProjectSettings', { project: id }) })
  const now = read.data?.sharedMemory
  const { save, status, busy } = useSave(['project', id], ['folder', id])
  if (read.isError && !now)
    return (
      <Row label={name} hint="Couldn't load this setting.">
        <Button size="sm" loading={read.isFetching} onClick={() => void read.refetch()}>
          Try again
        </Button>
      </Row>
    )
  return (
    <Row label={name} hint={now ? HINTS[now] : undefined}>
      {status}
      <Select label={`Memory of ${name}`} value={now ?? undefined} placeholder="Loading…" disabled={busy || !now} options={CHOICES} onValueChange={(sharedMemory) => void save(() => ask('local', 'updateProject', { project: id, sharedMemory }))} />
    </Row>
  )
}
