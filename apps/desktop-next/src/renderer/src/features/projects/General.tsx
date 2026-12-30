import { type QueryKey, useQuery } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { type ReactNode, useState } from 'react'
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
function Saved({ label, hint, field, value, placeholder, may, empty, max, refresh, onSave, children }: {
  label: string
  hint?: string
  field: string
  children?: ReactNode
  value: string
  placeholder?: string
  may: boolean
  empty?: boolean
  max?: number
  refresh: QueryKey[]
  onSave(value: string): Promise<unknown>
}) {
  // A blur saves only this field. Tab must still reach the next one while the request runs.
  const { save, busy, status } = useSave(...refresh)
  const [typed, setTyped] = useState<string>()
  const done = () => {
    const next = typed?.trim()
    setTyped(undefined)
    if (next !== undefined && next !== value && (next || empty)) void save(() => onSave(next))
  }
  return (
    <Row label={<span className="flex flex-wrap items-center gap-x-2">{label}{status}</span>} hint={hint}>
      <span className="flex items-center gap-2">
        <Input
          aria-label={field}
          disabled={!may || busy}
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
        {children}
      </span>
    </Row>
  )
}

export function General({ project }: { project: GatewayProject }) {
  const { id, name, repos, admin, personal } = project
  const { orgName } = useAccess()
  const org = orgName || 'the organization'
  const linked = useQuery({ queryKey: ['linked-repos'], queryFn: () => call('projects.linkedRepos'), retry: false, enabled: admin })
  const described = useQuery({ queryKey: ['project-description', id], queryFn: () => call('projects.description', { project: id }), retry: false })
  // Null: the server keeps none. A member sees the row when there is something to read.
  const about = typeof described.data === 'string' && (admin || described.data) ? described.data : null
  const listing = useSave(['project', id], ['project-setup', id])
  const more = (linked.data ?? []).filter(({ key }) => !repos.some((repo) => repo.key === key))
  return (
    <>
      <Section title="About">
        <Saved
          label="Name"
          hint={personal ? 'Only you see it.' : `Everyone in ${org} sees it.`}
          field="Project name"
          value={name}
          may={admin}
          refresh={[['project', id]]}
          onSave={(next) => call('projects.rename', { project: id, name: next }).then(readCloudProjects)}
        />
        {about !== null && (
          <Saved
            label="Description"
            field="Project description"
            value={about}
            placeholder="What it's for"
            empty
            max={2000}
            may={admin}
            refresh={[['project-description', id]]}
            onSave={(text) => call('projects.saveDescription', { project: id, text })}
          />
        )}
      </Section>
      <Section title={`Repositories (${repos.length})`} hint="Cloud machines clone each one at its branch." action={listing.status}>
        {repos.map((repo) => (
          <Saved
            key={repo.key}
            label={repo.name}
            field={`Branch of ${repo.name}`}
            value={repo.base}
            placeholder="The default branch"
            empty
            may={admin}
            refresh={[['project', id], ['project-setup', id]]}
            onSave={(base) => call('projects.setRepo', { project: id, repo: repo.key, base: base || null })}
          >
            {admin && (
              <IconButton
                icon={X}
                size="sm"
                label={`Remove ${repo.name}`}
                onClick={() => confirm({ title: `Remove ${repo.name} from ${name}?`, body: "New sessions won't have it. Copies that are already cloned aren't deleted. Nexus checks the project's setup again.", action: 'Remove', danger: true, run: () => call('projects.removeRepo', { project: id, repo: repo.key }).then(refreshLinks) })}
              />
            )}
          </Saved>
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
