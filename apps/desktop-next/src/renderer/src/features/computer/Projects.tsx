import { useQuery } from '@tanstack/react-query'
import { Pencil, Plus, SquarePen, Trash2 } from 'lucide-react'
import { useState } from 'react'
import { EditCommand } from '@/features/commands'
import { Block, confirm, DangerRow, Loaded, One, Row, SaveButton, Section, useSave } from '@/features/settings'
import { useOffered } from '@/models/engineSettings'
import { useLists } from '@/models/sessions'
import { readProjects } from '@/models/sessions/lists'
import { navigate } from '@/models/navigation'
import { ask } from '@/models/change'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { keyCaps } from '@/models/keys'
import { commands } from '@/models/registry'
import { addProject } from '@/models/sessions'
import { Badge, Button, IconButton, Input, Keys, ProjectIcon, Switch, Textarea } from '@/ui'
import type { Project as LocalProject, ProjectCommand, ProjectSettings } from '@shared/nexus-kit/protocol/types'
import { useDesktopData } from './data'
import { SettingsFile } from './SettingsFile'
import { Worktrees } from './Worktrees'
import { Cleanup, WorktreeFolders } from './WorktreeSettings'

const ARCHIVED = ['project', 'archived']

export function Projects() {
  const projects = useLists((s) => s.projects)
  const { aliases, visible } = useLists((s) => s.joined)
  const loaded = useLists((s) => s.loaded.local)
  const data = useDesktopData()
  const offered = useOffered('engineSettings')
  const listed = useOffered('projects')
  const archived = useQuery({ queryKey: ARCHIVED, queryFn: () => ask('local', 'listProjects', { archived: true }), enabled: !!listed, staleTime: 0 }).data?.projects ?? []
  /** Kept with its name: a project that is archived or comes back is for a moment in no list. */
  const [open, setOpen] = useState<LocalProject | null>(null)
  const local = projects.filter((p) => p.server === 'local')
  const [group, setGroup] = useState<LocalProject>()
  const parents = new Set(aliases.values())
  if (group && parents.has(group.id) && !open) return (
    <One from="Projects" title={group.name} back={() => setGroup(undefined)}>
      <Section title="On this computer">
        {local.filter((folder) => aliases.get(folder.id) === group.id).map((folder) => (
          <Listed key={folder.id} project={folder} open={() => setOpen(folder)} />
        ))}
      </Section>
    </One>
  )
  if (open) return <Project project={open.id} name={[...local, ...archived].find((p) => p.id === open.id)?.name ?? open.name} back={() => setOpen(null)} />
  const add = async () => {
    const folder = await call('app.pickFolder')
    if (folder) await addProject(folder)
  }
  const share = commands.get('project.add-to-org')
  return (
    <>
      <Section
        title="On this computer"
        anchor="projects"
        action={
          <>
            {share?.when?.() && (
              <Button size="sm" variant="ghost" onClick={share.run}>
                {share.label}
              </Button>
            )}
            {platform().has.folderPicker && (
              <Button size="sm" icon={Plus} onClick={() => void add()}>
                Add a folder
              </Button>
            )}
          </>
        }
      >
        {visible.filter(({ id }) => parents.has(id)).map((parent) => (
          <Row key={parent.id} anchor={`project-${parent.id}`} icon={ProjectIcon} label={parent.name} open={() => setGroup(parent)} />
        ))}
        {local.filter((folder) => !aliases.has(folder.id)).map((project) => (
          <Listed key={project.id} project={project} open={() => setOpen(project)} />
        ))}
        {local.length === 0 && <Row label={loaded ? 'No projects yet' : 'Loading projects…'} hint={loaded ? 'Add a folder to start a session in it.' : undefined} />}
      </Section>
      {archived.length > 0 && (
        <Section title="Archived" anchor="archived-projects" foot="Not in the sidebar. Their sessions and files are kept.">
          {archived.map((project) => (
            <Row key={project.id} icon={ProjectIcon} label={project.name} open={() => setOpen(project)}>
              <Unarchive project={project.id} />
            </Row>
          ))}
        </Section>
      )}
      <Worktrees />
      {data.data && (
        <>
          <Cleanup data={data.data} />
          <WorktreeFolders data={data.data} />
          {!offered && <SettingsFile path={data.data.settingsPath} />}
        </>
      )}
    </>
  )
}

const reads = {
  settings: (project: string) => ({ queryKey: ['project', project], queryFn: () => ask('local', 'getProjectSettings', { project }) }),
  commands: (project: string) => ({ queryKey: ['project', project, 'commands'], queryFn: () => ask('local', 'getProjectCommands', { project }) }),
}

/** A project of the list, and what it has of its own. */
function Listed({ project, open }: { project: LocalProject; open(): void }) {
  const settings = useQuery(reads.settings(project.id)).data
  const commands = useQuery(reads.commands(project.id)).data?.commands.length
  const own = [settings?.setup && 'Setup script', commands && `${commands} command${commands === 1 ? '' : 's'}`].filter(Boolean).join(' · ')
  return (
    <Row anchor={`project-${project.id}`} icon={ProjectIcon} label={project.name} hint={own || undefined} open={open}>
      {(settings?.pinned ?? project.pinned) && <Badge>Pinned</Badge>}
    </Row>
  )
}

const change = async (project: string, patch: { name?: string; setup?: string; pinned?: boolean; archived?: boolean }) => {
  await ask('local', 'updateProject', { project, ...patch })
  await readProjects()
  await queryClient.invalidateQueries({ queryKey: ARCHIVED })
}

function Unarchive({ project }: { project: string }) {
  const { save, busy, status } = useSave(['project', project])
  return (
    <>
      {status}
      <Button size="sm" disabled={busy} onClick={() => void save(() => change(project, { archived: false }))}>
        Unarchive
      </Button>
    </>
  )
}

/** One project, open: what new sessions get in it. */
function Project({ project, name, back }: { project: string; name: string; back(): void }) {
  const settings = useQuery(reads.settings(project))
  const commands = useQuery(reads.commands(project))
  return (
    <One
      from="Projects"
      back={back}
      title={name}
      action={
        <Button size="sm" icon={SquarePen} onClick={() => navigate('home', { project })}>
          New session
        </Button>
      }
    >
      <Loaded query={settings} what={`the settings of ${name}`}>
        {(data) => <Setup project={project} settings={data as ProjectSettings} back={back} />}
      </Loaded>
      <Loaded query={commands} what="its commands">
        {(data) => <Commands project={project} saved={data.commands} />}
      </Loaded>
    </One>
  )
}

function Setup({ project, settings, back }: { project: string; settings: ProjectSettings; back(): void }) {
  const save = useSave(['project', project])
  const [name, setName] = useState(settings.project.name)
  const [setup, setSetup] = useState(settings.setup ?? '')
  const set = (patch: Parameters<typeof change>[1]) => save.save(() => change(project, patch))
  return (
    <>
      <Section action={save.status}>
        <Row label="Name">
          <SaveButton changed={!!name.trim() && name.trim() !== settings.project.name} disabled={save.busy} onClick={() => void set({ name: name.trim() })} />
          <Input aria-label="Name" value={name} onChange={(e) => setName(e.target.value)} data-long className="w-56" />
        </Row>
        <Block
          label="Setup script"
          hint="Runs in each new worktree. Leave empty to use the Nexus default."
          action={
            <SaveButton changed={setup !== (settings.setup ?? '')} disabled={save.busy} onClick={() => void set({ setup })} />
          }
        >
          <Textarea aria-label="Setup script" value={setup} onChange={(e) => setSetup(e.target.value)} placeholder="npm ci" className="font-hint text-sm" />
        </Block>
        <Row label="Pinned">
          <Switch label="Pinned" checked={settings.pinned} onCheckedChange={(pinned) => void set({ pinned })} />
        </Row>
        <Row label="Archived">
          <Switch label="Archived" checked={settings.archived} onCheckedChange={(archived) => void set({ archived })} />
        </Row>
        <DangerRow
          label="Remove project"
          hint="The folder and its files stay on this computer."
          action="Remove"
          confirm={{
            title: `Remove ${settings.project.name}?`,
            body: 'The folder and its files stay on this computer.',
            run: async () => {
              await ask('local', 'removeProject', { project })
              await readProjects()
              back()
            },
          }}
        />
      </Section>
    </>
  )
}

function Commands({ project, saved }: { project: string; saved: ProjectCommand[] }) {
  const { save, status, busy } = useSave(['project', project, 'commands'])
  const [editing, setEditing] = useState<ProjectCommand | 'new'>()
  const set = (commands: ProjectCommand[]) => save(() => ask('local', 'setProjectCommands', { project, commands }))
  const id = editing === 'new' ? undefined : editing?.id
  return (
    <Section
      title="Commands"
      action={
        <>
          {status}
          <Button size="sm" icon={Plus} disabled={busy} onClick={() => setEditing('new')}>
            Add command
          </Button>
        </>
      }
    >
      {saved.map((one) => (
        <Row key={one.id} label={one.name} hint={<span className="font-hint break-all">{one.command}</span>}>
          {one.shortcut && <Keys caps={keyCaps(one.shortcut.replace(/Key|Digit/g, ''))} small />}
          <IconButton size="sm" icon={Pencil} label={`Edit ${one.name}`} disabled={busy} onClick={() => setEditing(one)} />
          <IconButton size="sm" icon={Trash2} label={`Delete ${one.name}`} disabled={busy} onClick={() => confirm({ title: `Delete “${one.name}”?`, action: 'Delete', danger: true, run: () => set(saved.filter((other) => other.id !== one.id)) })} />
        </Row>
      ))}
      {saved.length === 0 && <Row label="No commands yet" hint="Add one to run it from any session of this project." />}
      {editing && (
        <EditCommand
          had={editing === 'new' ? undefined : editing}
          others={saved.filter((one) => one.id !== id)}
          onClose={() => setEditing(undefined)}
          onSave={(next) => {
            setEditing(undefined)
            void set(id ? saved.map((one) => (one.id === id ? next : one)) : [...saved, next])
          }}
        />
      )}
    </Section>
  )
}
