import { useQuery } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { useState } from 'react'
import type { Candidate, GatewayProject, ProjectMember, Role } from '@shared/rest/projects'
import { PersonAvatar } from '@/features/faces'
import { confirm, Loaded, Note, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Button, IconButton, Select } from '@/ui'
import { Checklist } from './Checklist'
import { Head } from './Head'
import { canJoin, who } from './words'

const ROLES: { value: Role; label: string }[] = [
  { value: 'member', label: 'Member' },
  { value: 'admin', label: 'Admin' },
]

export function Members({ project }: { project: GatewayProject }) {
  const { orgName } = useAccess()
  const members = useQuery({ queryKey: ['project-members', project.id], queryFn: () => call('projects.members', { project: project.id }), retry: false, enabled: !project.personal })
  const people = useQuery({ queryKey: ['project-candidates'], queryFn: () => call('projects.candidates'), retry: false, enabled: !project.personal })
  const head = <Head title="Members" hint="Members see the project's sessions and start their own with its setup and secrets." />
  if (project.personal)
    return (
      <>
        {head}
        <Note>{project.name} is a personal project, so it has no members. Only you see its sessions.</Note>
      </>
    )
  return (
    <>
      {head}
      <Loaded query={members} what="the members">
        {(rows) => (
          <>
            <List project={project} rows={rows} people={people.data ?? []} />
            {project.admin && <Add project={project} rows={rows} people={people} />}
            <p className="px-1 text-sm text-muted-foreground">Admins change members, setup and secrets. The owners and admins of {orgName || 'the organization'} are admins of every project. Access to each repository is still set on GitHub.</p>
          </>
        )}
      </Loaded>
    </>
  )
}

function List({ project, rows, people }: { project: GatewayProject; rows: ProjectMember[]; people: readonly Candidate[] }) {
  const { userId } = useAccess()
  const { save, status, busy } = useSave(['project-members', project.id])
  return (
    <Section title={rows.length === 1 ? '1 member' : `${rows.length} members`} action={status}>
      {rows.map((row) => {
        const known = people.find(({ kind, id }) => kind === row.kind && id === row.id)
        const name = who(known, row)
        return (
          <Row key={`${row.kind}:${row.id}`} lead={<PersonAvatar person={row.kind === 'team' ? undefined : row.id} name={name} square={row.kind === 'team'} />} label={name} hint={row.id === userId ? 'You' : row.kind === 'team' ? `Team${known ? ` · ${known.detail}` : ''}` : known?.detail}>
            <Select label={`Role of ${name}`} value={row.role} options={ROLES} disabled={!project.admin || busy} onValueChange={(role) => role !== row.role && void save(() => call('projects.setMember', { project: project.id, kind: row.kind, id: row.id, role }))} />
            {project.admin && (
              <IconButton
                icon={X}
                size="sm"
                label={`Remove ${name}`}
                onClick={() => confirm({ title: `Remove ${name} from ${project.name}?`, body: 'They can no longer see its sessions or start new ones here. They keep their own sessions.', action: 'Remove', danger: true, run: () => call('projects.removeMember', { project: project.id, kind: row.kind, id: row.id }) })}
              />
            )}
          </Row>
        )
      })}
      {rows.length === 0 && <Row label="No members yet" />}
    </Section>
  )
}

function Add({ project, rows, people }: { project: GatewayProject; rows: ProjectMember[]; people: ReturnType<typeof useQuery<Candidate[]>> }) {
  const [picked, setPicked] = useState<string[]>([])
  const [role, setRole] = useState<Role>('member')
  const { save, status, busy } = useSave(['project-members', project.id])
  const list = canJoin(people.data ?? [], rows).map((one) => ({ ...one, key: `${one.kind}:${one.id}` }))
  // One call each. Who was not added stays picked, so the button tries only them again.
  const add = async () => {
    const chosen = list.filter(({ key }) => picked.includes(key))
    const missed: typeof chosen = []
    for (const { kind, id, key, ...one } of chosen) await call('projects.setMember', { project: project.id, kind, id, role }).catch(() => missed.push({ kind, id, key, ...one }))
    setPicked(missed.map(({ key }) => key))
    if (missed.length) throw new Error(`${missed.map(({ name }) => name).join(', ')} ${missed.length === 1 ? "wasn't" : "weren't"} added.`)
  }
  return (
    <Section title="Add people" action={status}>
      <div className="flex flex-col gap-3 py-3">
        <Checklist label="People and teams" query={people} rows={list} picked={picked} onToggle={({ key }) => setPicked(picked.includes(key) ? picked.filter((one) => one !== key) : [...picked, key])} empty="No one else to add." />
        <div className="flex items-center justify-end gap-2">
          <Select label="Add as" value={role} options={ROLES} onValueChange={(next) => setRole(next as Role)} />
          <Button disabled={!picked.length} loading={busy} onClick={() => void save(add)}>
            {picked.length ? `Add ${picked.length}` : 'Add'}
          </Button>
        </div>
      </div>
    </Section>
  )
}
