import { useQuery } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { useState } from 'react'
import type { GatewayProject } from '@shared/rest/projects'
import { confirm, DangerRow, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { refreshLinks } from '@/models/sessions/lists'
import { readCloudProjects } from '@/models/sessions'
import { call } from '@/services/platform'
import { IconButton, Input, Select } from '@/ui'

/** A field that saves on Enter and when it is left. Nothing typed, or Escape, keeps what was there. */
function Saved({ label, value, placeholder, may, empty, max, onSave }: { label: string; value: string; placeholder?: string; may: boolean; empty?: boolean; max?: number; onSave(value: string): void }) {
  const [typed, setTyped] = useState<string>()
  const done = () => {
    const next = typed?.trim()
    setTyped(undefined)
    if (next !== undefined && next !== value && (next || empty)) onSave(next)
  }
  return (
    <Input
      aria-label={label}
      disabled={!may}
      value={typed ?? value}
      placeholder={placeholder}
      maxLength={max}
      className="w-56"
      onChange={(event) => setTyped(event.target.value)}
      onBlur={done}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return
        if (event.key === 'Enter') event.currentTarget.blur()
        if (event.key === 'Escape' && typed !== undefined) {
          event.stopPropagation()
          setTyped(undefined)
        }
      }}
    />
  )
}

export function General({ project }: { project: GatewayProject }) {
  const { id, name, repos, admin, personal } = project
  const { orgName } = useAccess()
  const org = orgName || 'the organization'
  const linked = useQuery({ queryKey: ['linked-repos'], queryFn: () => call('projects.linkedRepos'), retry: false, enabled: admin })
  const described = useQuery({ queryKey: ['project-description', id], queryFn: () => call('projects.description', { project: id }), retry: false })
  const naming = useSave(['project', id], ['project-description', id])
  // Null: the server keeps none. A member sees the row when there is something to read.
  const about = typeof described.data === 'string' && (admin || described.data) ? described.data : null
  const listing = useSave(['project', id], ['project-setup', id])
  const more = (linked.data ?? []).filter(({ key }) => !repos.some((repo) => repo.key === key))
  return (
    <>
      <Section title="About" action={naming.status}>
        <Row label="Name" hint={personal ? 'Only you see it.' : `Everyone in ${org} sees it.`}>
          <Saved label="Project name" value={name} may={admin && !naming.busy} onSave={(next) => void naming.save(() => call('projects.rename', { project: id, name: next }).then(readCloudProjects))} />
        </Row>
        {about !== null && (
          <Row label="Description">
            <Saved label="Project description" value={about} placeholder="What it's for" empty max={2000} may={admin && !naming.busy} onSave={(text) => void naming.save(() => call('projects.saveDescription', { project: id, text }))} />
          </Row>
        )}
      </Section>
      <Section title={`Repositories (${repos.length})`} hint="Cloud machines clone each one at its branch." action={listing.status}>
        {repos.map((repo) => (
          <Row key={repo.key} label={repo.name}>
            <span className="flex items-center gap-2">
            <Saved label={`Branch of ${repo.name}`} value={repo.base} placeholder="The default branch" empty may={admin && !listing.busy} onSave={(base) => void listing.save(() => call('projects.setRepo', { project: id, repo: repo.key, base: base || null }))} />
            {admin && (
              <IconButton
                icon={X}
                size="sm"
                label={`Remove ${repo.name}`}
                onClick={() => confirm({ title: `Remove ${repo.name} from ${name}?`, body: "New sessions won't have it. Copies that are already cloned aren't deleted. Nexus checks the project's setup again.", action: 'Remove', danger: true, run: () => call('projects.removeRepo', { project: id, repo: repo.key }).then(refreshLinks) })}
              />
            )}
            </span>
          </Row>
        ))}
        {repos.length === 0 && <Row label="No repositories yet" hint="Sessions start in an empty folder." />}
        {admin && (
          <Row label="Add a repository" hint={linked.isError ? `Couldn't load the linked repositories. ${linked.error.message}` : linked.data && more.length === 0 ? `This project already has every repository linked to ${org}.` : undefined}>
            {more.length > 0 && <Select key={repos.length} label="Add a repository" value={undefined} placeholder="Pick one…" disabled={listing.busy} options={more.map((repo) => ({ value: repo.key, label: repo.name }))} onValueChange={(repo) => void listing.save(() => call('projects.setRepo', { project: id, repo }).then(refreshLinks))} />}
          </Row>
        )}
      </Section>
      {admin && (
        <Section title="Danger zone">
          <DangerRow
            label="Delete this project"
            hint={personal ? "Removes it from your projects. Sessions on your computers aren't deleted." : `Removes it for everyone in ${org}. Sessions on people's computers aren't deleted.`}
            action="Delete project"
            confirm={{
              title: personal ? `Delete ${name}?` : `Delete ${name} from ${org}?`,
              body: `${personal ? '' : `It is deleted for everyone in ${org}. `}Its members, secrets, setup and repository links are deleted. This can't be undone.`,
              run: async () => {
                await call('projects.delete', { project: id })
                navigate('home')
                notify(`${name} was deleted`)
                void readCloudProjects()
              },
            }}
          />
        </Section>
      )}
    </>
  )
}
