import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useCopy, usePlaceChoice } from '@/models/copies'
import { Brain, Ellipsis, FolderCog, Laptop, Shield } from 'lucide-react'
import type { GatewayProject } from '@shared/rest/projects'
import { Row, Section } from '@/features/settings'
import { canClone } from '@/models/clones'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { addProject, useLists } from '@/models/sessions'
import { call, platform } from '@/services/platform'
import { Button, IconButton, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { Head } from './Head'
import { copiesOf } from './words'

/** A folder that could be this project's, before it is picked: its own trust and memory. The project's are on its pages. */
const FolderTrust = ({ folder, name }: { folder: string; name: string }) => (
  <IconButton size="sm" icon={Shield} label={`Trust and memory for ${name}`} onClick={() => openOverlay('folder-settings', { project: folder })} />
)

/** The project's repositories on this computer. The person's own, admin or not. */
export function Here({ project }: { project: GatewayProject }) {
  const local = useLists((s) => s.projects).filter(({ server }) => server === 'local')
  const folders = useLists((s) => s.joined.candidates.get(project.id)) ?? []
  const saved = useCopy((s) => s[project.id])
  const active = folders.find(({ id }) => id === saved)
  const [changing, setChanging] = useState(false)
  const paths = useQuery({ queryKey: ['project-folders', folders.map(({ id }) => id).join()], queryFn: () => call('local.projectFolders'), enabled: folders.length > 0 }).data
  const folder = async () => {
    const picked = await call('app.pickFolder')
    if (picked) await addProject(picked)
  }
  return (
    <>
      <Head
        title="This computer"
        hint="Sessions in these folders run on this computer, with your own files. Only you see what's set here."
        action={
          platform().has.folderPicker && (
            <Button size="sm" onClick={() => void folder()}>
              Add a folder
            </Button>
          )
        }
      />
      <Section foot="Sessions on this computer don't use the project's secrets, instructions or setup script yet.">
        {active && <Row label="Project folder" hint={paths?.[active.id] ?? active.name}>
          <Button size="sm" onClick={() => setChanging(!changing)}>{changing ? 'Cancel' : 'Change'}</Button>
          <Button size="sm" variant="ghost" onClick={() => useCopy.put(project.id, undefined)}>Forget</Button>
        </Row>}
        {(!active || changing) && folders.map(({ id, name }) => (
          <Row key={id} label={paths?.[id] ?? name}>
            <Button size="sm" onClick={() => { useCopy.put(project.id, id); setChanging(false) }}>Use this folder</Button>
            <FolderTrust folder={id} name={name} />
          </Row>
        ))}
        {project.repos.map((repo) => {
          const copies = copiesOf(repo.name, local)
          return copies.length ? (
            copies.map((copy) => (
              <Row key={copy.id} icon={Laptop} label={copy.name} hint={repo.name}>
                <Button size="sm" aria-label={`New session in ${copy.name}`} onClick={() => {
                  if (folders.includes(copy)) {
                    useCopy.put(project.id, copy.id)
                    usePlaceChoice.put(project.id, 'local')
                  }
                  navigate('home', { project: copy.id })
                }}>
                  New session
                </Button>
                <Menu>
                  <MenuTrigger asChild>
                    <IconButton size="sm" icon={Ellipsis} label={`More for ${copy.name}`} />
                  </MenuTrigger>
                  <MenuContent align="end">
                    <MenuItem icon={Shield} movesFocus onSelect={() => openOverlay('folder-settings', { project: copy.id })}>
                      Trust and memory…
                    </MenuItem>
                    <MenuItem icon={FolderCog} onSelect={() => navigate('settings', { section: 'projects' })}>
                      Setup and commands
                    </MenuItem>
                  </MenuContent>
                </Menu>
              </Row>
            ))
          ) : (
            <Row key={repo.key} label={repo.name} hint="Not on this computer">
              <Button size="sm" aria-label={`Clone ${repo.name}`} onClick={() => openOverlay('clone-project', { source: repo.name, onFolder: () => void folder(), onDone: () => {} })}>
                Clone
              </Button>
            </Row>
          )
        })}
        {project.repos.length === 0 && <Row label="No repositories yet" hint="Add one in Repositories, then clone it here." />}
        {project.repos.length > 0 && !canClone() && <Row label="Can't find this project's folders" hint="The background service on this computer is too old. Update Nexus." />}
      </Section>
      <Section title="Agents on this computer">
        <Row icon={Shield} label="Trust" hint="Whether agents use this project's own settings and hooks without asking." open={() => navigate('project', { project: project.id, tab: 'trust' })} />
        <Row icon={Brain} label="Memory" hint="How agents share notes here, and the notes they saved." open={() => navigate('project', { project: project.id, tab: 'memory' })} />
      </Section>
    </>
  )
}
