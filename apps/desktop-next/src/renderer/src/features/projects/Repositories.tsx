import { useQuery } from '@tanstack/react-query'
import { ArrowUpRight, Download, Ellipsis, Trash2 } from 'lucide-react'
import type { GatewayProject, ProjectRepo } from '@shared/rest/projects'
import { confirm, Row, Section, Status, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { canClone } from '@/models/clones'
import { openOverlay } from '@/models/overlay'
import { addProject, useLists } from '@/models/sessions'
import { refreshLinks } from '@/models/sessions/lists'
import { call, platform } from '@/services/platform'
import { IconButton, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Select } from '@/ui'
import { Head } from './Head'
import { useSaved } from './Saved'
import { copiesOf } from './words'

/** The repositories that cloud machines clone, at their branch, and whether each is on this computer. */
export function Repositories({ project }: { project: GatewayProject }) {
  const { id, repos, admin } = project
  const { orgName } = useAccess()
  const linked = useQuery({ queryKey: ['linked-repos'], queryFn: () => call('projects.linkedRepos'), retry: false, enabled: admin })
  const listing = useSave(['project', id], ['project-setup', id])
  const more = (linked.data ?? []).filter(({ key }) => !repos.some((repo) => repo.key === key))
  const add = admin && more.length > 0 && (
    <Select key={repos.length} label="Add a repository" value={undefined} placeholder="Add a repository…" disabled={listing.busy} options={more.map((repo) => ({ value: repo.key, label: repo.name }))} onValueChange={(repo) => void listing.save(() => call('projects.setRepo', { project: id, repo }).then(refreshLinks))} />
  )
  const why = admin && (linked.isError ? `Couldn't load the linked repositories. ${linked.error.message}` : linked.data && more.length === 0 && repos.length > 0 ? `Every repository linked to ${orgName || 'the organization'} is in this project.` : undefined)
  return (
    <>
      <Head title="Repositories" hint="Cloud machines clone each one at its branch. Leave the branch empty for the repository's default." action={<>{listing.status}{add}</>} />
      <Section foot={why || undefined}>
        {repos.map((repo) => <Repo key={repo.key} project={project} repo={repo} />)}
        {repos.length === 0 && <Row label="No repositories yet" hint="Sessions start in an empty folder." />}
      </Section>
    </>
  )
}

function Repo({ project, repo }: { project: GatewayProject; repo: ProjectRepo }) {
  const local = useLists((s) => s.projects).filter(({ server }) => server === 'local')
  const here = platform().has.localEngine
  const cloned = here && copiesOf(repo.name, local).length > 0
  const { input, status } = useSaved({
    field: `Branch of ${repo.name}`,
    value: repo.base,
    placeholder: 'Default branch',
    empty: true,
    may: project.admin,
    // The field's own `w-full` would push the menu to a line of its own.
    className: 'w-44! font-mono phone:w-full!',
    refresh: [['project', project.id], ['project-setup', project.id]],
    onSave: (base) => call('projects.setRepo', { project: project.id, repo: repo.key, base: base || null }),
  })
  const folder = async () => {
    const picked = await call('app.pickFolder')
    if (picked) await addProject(picked)
  }
  const remove = () => confirm({ title: `Remove ${repo.name} from ${project.name}?`, body: "New sessions won't have it. Copies that are already cloned aren't deleted. Nexus checks the project's setup again.", action: 'Remove', danger: true, run: () => call('projects.removeRepo', { project: project.id, repo: repo.key }).then(refreshLinks) })
  return (
    <Row label={<span className="break-all">{repo.name}</span>} hint={here && (cloned ? <Status tone="good">Cloned here</Status> : <Status>Not cloned here</Status>)}>
      {status}
      {input}
      <Menu>
        <MenuTrigger asChild>
          <IconButton size="sm" icon={Ellipsis} label={`More for ${repo.name}`} />
        </MenuTrigger>
        <MenuContent align="end">
          {here && !cloned && canClone() && (
            <MenuItem icon={Download} movesFocus onSelect={() => openOverlay('clone-project', { source: repo.name, onFolder: () => void folder(), onDone: () => {} })}>
              Clone here
            </MenuItem>
          )}
          <MenuItem icon={ArrowUpRight} onSelect={() => void call('app.openExternal', { url: `https://github.com/${repo.name}` })}>
            Open on GitHub
          </MenuItem>
          {project.admin && (
            <>
              <MenuSeparator />
              <MenuItem icon={Trash2} destructive movesFocus onSelect={remove}>
                Remove from project…
              </MenuItem>
            </>
          )}
        </MenuContent>
      </Menu>
    </Row>
  )
}
