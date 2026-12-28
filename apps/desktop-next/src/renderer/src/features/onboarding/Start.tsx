import { useQuery } from '@tanstack/react-query'
import { Download, FolderOpen, MessageCircleDashed } from 'lucide-react'
import { useState } from 'react'
import { keepLast, lastProject, NONE, startWithoutProject } from '@/features/home'
import { LocalBanner } from '@/features/local-banner'
import { useCloudNotYet } from '@/features/safety'
import { Choice, Choices } from '@/features/stage'
import { useSignedIn } from '@/models/account'
import { NOT_ALLOWED, useConnection } from '@/models/connection'
import { plain } from '@/models/desktop'
import { openOverlay } from '@/models/overlay'
import { pickRepository, repoGoes, useFreeRepos } from '@/models/repositories'
import { addProject, useLists } from '@/models/sessions'
import { useWorkspaceProject } from '@/models/sessions/noProject'
import { call, platform } from '@/services/platform'
import { AgentMark, Button, Icon, ProjectIcon, SearchField } from '@/ui'
import { FOLDER, firstPick, repoPick } from './pick'
import { on, settled, StepFrame } from './StepFrame'

/** More than this, and a search stands over the list. */
const MANY = 8

/** Where the first session works. One pick, and the app opens there. */
export function Start() {
  const workspace = useWorkspaceProject()
  const projects = useLists((s) => s.projects)
    .filter(({ id }) => id !== workspace)
    .sort((a, b) => Number(b.server === 'local') - Number(a.server === 'local'))
  const loaded = useLists((s) => s.loaded.local)
  const engine = useConnection((s) => s.state)
  const signedIn = !!useSignedIn()
  const picks = platform().has.folderPicker
  const ready = engine === 'ready'
  const starting = picks && (engine === 'starting' || (ready && !loaded))
  const here = projects.filter(({ server }) => server === 'local')
  const folders = useQuery({ queryKey: ['project-folders', here.map(({ id }) => id).join()], queryFn: () => call('local.projectFolders'), enabled: ready && here.length > 0 }).data
  const goes = repoGoes(signedIn, !!useCloudNotYet(), platform().has.localEngine)
  const linked = useFreeRepos(signedIn, projects, goes)
  const { repos } = linked
  const [last] = useState(lastProject)
  const [chosen, setChosen] = useState<string>()
  const [query, setQuery] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()

  const answers = [...projects.map(({ id }) => id), ...repos.map(repoPick), FOLDER, NONE]
  const picked = chosen && answers.includes(chosen) ? chosen : firstPick(projects, repos, last, picks && (ready || starting), goes === 'cloud')
  // The answer that is on must not change under the person's hand.
  const reading = !chosen && !projects.length && ((signedIn && linked.isPending) || starting)

  const next = async (answer = picked): Promise<void> => {
    const copy = goes === 'here' && repos.find((one) => repoPick(one) === answer)
    if (copy) return openOverlay('clone-project', { source: copy.name, onFolder: () => void next(FOLDER), onDone: (id) => void next(id) })
    setBusy(true)
    setError(undefined)
    try {
      const repo = repos.find((one) => repoPick(one) === answer)
      const folder = answer === FOLDER ? await call('app.pickFolder') : undefined
      const id = repo ? repo.key : answer === FOLDER ? folder && (await addProject(folder)) : answer
      if (!id) return
      // Its project is made with the first session.
      if (repo) pickRepository(repo)
      else if (id === NONE) startWithoutProject()
      else keepLast(id)
      settled('project')
      on('project')
    } catch (refused) {
      setError(`Couldn't open it. ${plain(refused).message}`)
    } finally {
      setBusy(false)
    }
  }
  const long = projects.length + repos.length > MANY
  const finds = (name: string) => !long || name.toLowerCase().includes(query.trim().toLowerCase())
  const row = (id: string) => ({ name: 'start', picked: id === picked && !reading, onPick: () => setChosen(id) })
  return (
    <StepFrame
      step="project"
      title="Choose a project"
      error={error}
      next={{ label: picked === FOLDER ? 'Open folder…' : 'Start', run: () => void next(), busy, disabled: reading || (picked === FOLDER && !ready) }}
      body={
        <>
          {engine === 'not-allowed' && <p role="status" className="text-center text-sm text-muted-foreground">{NOT_ALLOWED}</p>}
          {picks && (
            <div className="empty:hidden">
              <LocalBanner />
            </div>
          )}
          {long && <SearchField aria-label="Search" placeholder="Search projects and repositories" value={query} onChange={(event) => setQuery(event.target.value)} />}
          <Choices label="Project" less={long}>
            {projects
              .filter(({ name }) => finds(name))
              .map(({ id, name, server }) => (
                <Choice key={id} {...row(id)} icon={<Icon icon={ProjectIcon} size={18} />} label={name} detail={server === 'cloud' ? 'Project in the cloud' : (folders?.[id] ?? 'Project on this computer')} />
              ))}
            {picks && (
              <Choice
                {...row(FOLDER)}
                icon={<Icon icon={FolderOpen} size={18} />}
                label={here.length ? 'Open another folder' : 'Open a folder'}
                detail={starting ? <span role="status">Starting Nexus on this computer…</span> : 'Your code, or any files on this computer'}
                disabled={!ready && !starting}
              />
            )}
            {repos
              .filter(({ name }) => finds(name))
              .map((repo) => (
                <Choice key={repo.key} {...row(repoPick(repo))} icon={<AgentMark of="github" size={17} />} label={repo.name} detail="Repository on GitHub" />
              ))}
            <Choice {...row(NONE)} icon={<Icon icon={MessageCircleDashed} size={18} />} label="No project" detail="Ask a question or try an idea first" />
          </Choices>
          {picks && !linked.linked && (
            <Button size="sm" variant="ghost" icon={Download} className="-my-1 self-center text-muted-foreground" disabled={!ready || busy} onClick={() => openOverlay('clone-project', { onFolder: () => void next(FOLDER), onDone: setChosen })}>
              Clone a repository…
            </Button>
          )}
        </>
      }
    >
      You can add more any time.
    </StepFrame>
  )
}
