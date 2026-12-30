import { type FormEvent, type KeyboardEvent, type ReactNode, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { Candidate, LinkedRepo } from '@shared/rest/projects'
import { useAccess } from '@/models/access'
import { wantCursor } from '@/models/box'
import { focusComposer } from '@/models/ide'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { readCloudProjects, useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import { Button, Dialog, Input, Segmented } from '@/ui'
import { NoRepos } from './NoRepos'
import { PeoplePick } from './PeoplePick'
import { RepoPick, REPO_BOX } from './RepoPick'
import { recentFirst, runSteps, type Step, stepsOf, stepWords, suggestedName } from './words'

/** A quiet line: what it is on the left, the choice on the right. */
const Line = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="flex min-h-8 items-center gap-3">
    <span className="w-24 shrink-0 text-sm font-medium max-sm:w-16">{label}</span>
    <div className="flex min-w-0 flex-1 justify-start">{children}</div>
  </div>
)

/** A project of the organization or the person's own: its name, its repositories and its people. */
export function NewProject({ close }: OverlayProps<'new-project'>) {
  const access = useAccess()
  const [typed, setTyped] = useState<string>()
  const [description, setDescription] = useState('')
  const [personal, setPersonal] = useState(false)
  const [repos, setRepos] = useState<LinkedRepo[]>([])
  const [people, setPeople] = useState<Candidate[]>([])
  const [doing, setDoing] = useState('')
  const busy = useRef(false)
  /** Set once the project is there: what did not save, to try only that again. */
  const [half, setHalf] = useState<{ project?: string; left: Step[]; error?: string }>()
  const linked = useQuery({ queryKey: ['linked-repos'], queryFn: () => call('projects.linkedRepos'), retry: false })
  const projects = useQuery({ queryKey: ['projects-all'], queryFn: () => call('projects.all'), retry: false, refetchOnMount: 'always' })
  const candidates = useQuery({ queryKey: ['project-candidates'], queryFn: () => call('projects.candidates'), retry: false, enabled: !access.personal })
  /** As the window opened: the list does not reorder under the pointer. */
  const [before] = useState(() => {
    const { sessions, projects } = useLists.getState()
    return { sessions: [...sessions.values()].map(({ row }) => row), projects }
  })
  const made = half?.project
  const alone = personal || access.personal
  // Both lists, so that the order is there at once. Without the projects, the list still comes.
  const loading = linked.isPending || projects.isPending
  const listed = loading ? [] : recentFirst(linked.data ?? [], [...(projects.data ?? []), ...before.projects], before.sessions)
  const name = typed ?? suggestedName(repos[0], projects.data ?? [])
  const none = !loading && !linked.isError && listed.length === 0

  const toggleRepo = (repo: LinkedRepo) => setRepos((all) => (all.some(({ key }) => key === repo.key) ? all.filter(({ key }) => key !== repo.key) : [...all, repo]))
  const toggleOne = (one: Candidate) => setPeople((all) => (all.some((x) => x.kind === one.kind && x.id === one.id) ? all.filter((x) => x.kind !== one.kind || x.id !== one.id) : [...all, one]))

  const run = async (step: Step, project: string | undefined) => {
    if (step.kind === 'create') return (await call('projects.create', { name: name.trim(), personal: personal && !access.personal })).id
    if (step.kind === 'describe') {
      // An older server keeps none: the project is still made, and the person hears it.
      if (!(await call('projects.saveDescription', { project: project!, text: step.text }))) notify("The description wasn't saved. This server can't keep one yet.")
    } else if (step.kind === 'repo') await call('projects.setRepo', { project: project!, repo: step.repo.key })
    else await call('projects.setMember', { project: project!, kind: step.person.kind, id: step.person.id, role: step.person.role })
  }
  /** Where a session in it can start, with the cursor in its box. */
  const start = (project: string) => {
    close()
    wantCursor('home')
    navigate('home', { project })
    focusComposer()
  }
  const submit = async (event?: FormEvent) => {
    event?.preventDefault()
    if (busy.current || (!made && !name.trim())) return
    busy.current = true
    const steps = made ? half.left : stepsOf({ name, description, personal: alone, repos, people: people.map(({ kind, id, name }) => ({ kind, id, name, role: 'member' })) })
    const done = await runSteps(steps, made, run, (step) => setDoing(stepWords(step)))
    // The start page needs it in the list.
    if (done.project) await readCloudProjects()
    busy.current = false
    setDoing('')
    if (done.error || !done.project) return setHalf(done)
    start(done.project)
    notify(`${name.trim()} was created`, { tone: 'success' })
  }
  const leave = () => {
    close()
    if (made) navigate('project', { project: made })
  }
  const keys = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) void submit(event)
  }
  return (
    <Dialog
      open
      full
      onOpenChange={(open) => !open && !doing && leave()}
      // Escape in a search with words empties it, and the window stays.
      onEscape={(event) => event.target instanceof HTMLInputElement && event.target.matches('[data-repo-search]') && event.target.value && event.preventDefault()}
      title={made ? `${name.trim()} was created` : 'New project'}
      description={made ? 'Try again to save only the items listed below.' : undefined}
      className={made ? undefined : 'w-[min(640px,calc(100vw-32px))]'}
      footer={
        <>
          <span role="status" className="mr-auto min-w-0 truncate text-sm text-muted-foreground">
            {doing}
          </span>
          <Button onClick={leave} disabled={!!doing}>
            {made ? 'Open the project' : 'Cancel'}
          </Button>
          <Button variant="primary" loading={!!doing} disabled={!made && !name.trim()} onClick={() => void submit()}>
            {made ? 'Try again' : 'Create project'}
          </Button>
        </>
      }
    >
      <form onSubmit={(event) => void submit(event)} onKeyDown={keys} className="flex flex-col gap-3 max-sm:flex-1">
        {half?.error && (
          <p role="alert" className="text-sm text-destructive [overflow-wrap:anywhere]">
            {made && <span className="block">Not saved: {half.left.map((step) => (step.kind === 'repo' ? step.repo.name : step.kind === 'person' ? step.person.name : 'Description')).join(', ')}</span>}
            {half.error}
          </p>
        )}
        {!made && (
          <>
            <Line label="Name">
              <Input autoFocus aria-label="Name" value={name} maxLength={80} placeholder="Project name" onChange={(event) => setTyped(event.target.value)} />
            </Line>
            <Line label="Description">
              <Input aria-label="Description" value={description} maxLength={2000} placeholder="Optional" onChange={(event) => setDescription(event.target.value)} />
            </Line>
            {/* None is as good a choice as any: a session then starts in an empty folder. */}
            <div className="mt-1 flex items-baseline gap-2">
              <span className="text-sm font-medium">Repositories</span>
              <span className="text-xs text-muted-foreground">Optional</span>
            </div>
            {linked.isError ? (
              <div className={`${REPO_BOX} items-center justify-center gap-3 px-6 text-center`}>
                <p role="alert" className="text-sm text-muted-foreground">
                  Couldn&apos;t load your repositories. {linked.error.message}
                </p>
                <Button onClick={() => void linked.refetch()}>Try again</Button>
              </div>
            ) : none ? (
              <NoRepos org={access.orgName || 'your organization'} admins={(candidates.data ?? []).filter(({ kind, orgAdmin }) => kind === 'user' && orgAdmin)} onChange={() => void linked.refetch()} />
            ) : (
              <RepoPick repos={listed} loading={loading} picked={repos} onToggle={toggleRepo} />
            )}
            {!access.personal && (
              <div className="mt-1 flex shrink-0 flex-col gap-2">
                <Line label="Owner">
                  <Segmented label="Owner" value={personal ? 'me' : 'org'} options={[{ value: 'org', label: access.orgName || 'Organization' }, { value: 'me', label: 'Only me' }]} onValueChange={(value) => setPersonal(value === 'me')} />
                </Line>
                <Line label="People">{personal ? <span className="px-2.5 text-sm text-muted-foreground">Only you</span> : <PeoplePick query={candidates} picked={people} onToggle={toggleOne} />}</Line>
              </div>
            )}
          </>
        )}
        <button type="submit" hidden />
      </form>
    </Dialog>
  )
}
