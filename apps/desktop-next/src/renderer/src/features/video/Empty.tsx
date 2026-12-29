import { useQuery } from '@tanstack/react-query'
import { Clapperboard, LockKeyhole, RefreshCw } from 'lucide-react'
import { useEffect } from 'react'
import type { FilmNone, FilmState } from '@shared/contract'
import { showHidden } from '@shared/links'
import { messageBox } from '@/models/box'
import { addToDraft } from '@/models/drafts'
import { failed } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { useProject, useSessionRow } from '@/models/sessions'
import { byName, projectLabel } from '@/models/film/films'
import { call } from '@/services/platform'
import { Button, EmptyState, IconButton, Spinner } from '@/ui'
import { useAim } from '@/ui/aim'

function reload(session: string) {
  void call('app.film.reload', { session }).catch(failed("Couldn't reload the video"))
}

export function Reload({ session }: { session: string }) {
  return <IconButton icon={RefreshCw} label="Reload" onClick={() => reload(session)} />
}

export function Ask({ session, draft, label }: { session: string; draft: string; label: string }) {
  return <Button size="sm" variant="primary" onClick={() => {
    addToDraft(session, draft)
    messageBox()?.focus()
  }}>{label}</Button>
}

function Trust({ session }: { session: string }) {
  const project = useSessionRow(session)?.project
  return (
    <>
      {project && <AfterTrust session={session} project={project} />}
      <Button variant="primary" disabled={!project} onClick={() => project && openOverlay('folder-settings', { project })}>Trust this folder…</Button>
    </>
  )
}

function AfterTrust({ session, project }: { session: string; project: string }) {
  const trusted = useQuery({ queryKey: ['folder', project], queryFn: () => call('local.folder', { project }), retry: false }).data?.trusted
  useEffect(() => {
    if (trusted) reload(session)
  }, [session, trusted])
  return null
}

function Allow({ session, projects, open, asking, ...state }: FilmState) {
  const project = asking ? asking.project : state.project
  const aim = useAim(project ?? undefined)
  // The session's own folder can be a worktree with a made-up name. The person knows the project's.
  const known = useProject(useSessionRow(session)?.project)?.name
  const at = projects.find((one) => one.path === project)
  const name = at ? projectLabel(at, known) : project === '' ? known : undefined
  const film = asking?.composition
  return (
    <EmptyState title={film ? `Play “${showHidden(film)}”?` : `Play the films in “${showHidden(name || 'this project')}”?`} icon={LockKeyhole}
      description={(film ? `It is in “${showHidden(name || 'this project')}”. ` : '') + "Playing a film runs this project's code on this computer."}
      action={<div className="flex flex-col items-center gap-2"><Button className="h-auto flex-col gap-0.5! py-2 whitespace-normal!" disabled={project === null} variant="primary" {...aim(() => {
        if (project !== null) void call('app.film.allow', { session, project }).catch(failed("Couldn't allow this project"))
      })}>
        <span>Play this project's films</span>
        <span className="text-xs font-normal">Run code with file and network access</span>
      </Button>
      {asking && open && <Button size="sm" variant="ghost" className="max-w-full" onClick={() => void call('app.film.choose', { session }).catch(failed("Couldn't open the film"))}>
        <span className="truncate">Back to {open.id}</span>
      </Button>}</div>} />
  )
}

function reason(none: FilmNone, session: string) {
  const make = (draft: string) => <Ask session={session} draft={draft} label="Ask the agent to make a film" />
  const card = (title: string, description: string, action?: React.ReactNode) => <EmptyState icon={Clapperboard} title={title} description={description} action={action} />
  switch (none.why) {
    case 'cloud': return card('Video is unavailable in cloud sessions', 'Open a local session to preview a film.')
    case 'untrusted': return card('Folder not trusted', 'Trust the folder before you run its code.', <Trust session={session} />)
    case 'no-project': return card('No Remotion project', 'Open a folder with a Remotion project or ask the agent to create one.',
      make('Set up a Remotion project in this folder and make a film.'))
    case 'no-film': return card('No films found', 'This Remotion project has no films yet.', make('Add a film to this Remotion project.'))
    case 'missing': {
      const packages = none.needs.join(', ')
      return card('Missing packages', `This project needs these packages: ${packages}.`,
        <div className="flex items-center gap-2">
          <Ask session={session} draft={`Install the missing packages for this Remotion project: ${packages}.`} label="Ask the agent to install them" />
          <Reload session={session} />
        </div>)
    }
    case 'unsupported': return card('Preview unavailable', none.text,
      <Ask session={session} draft={`Help me preview this film. ${none.text}`} label="Ask the agent about it" />)
    case 'ask': return
  }
}

export function Empty({ state }: { state: FilmState }) {
  const { none, session } = state
  if (state.asking) return <Allow {...state} />
  if (none) return reason(none, session) ?? <Allow {...state} />
  if (state.problem) return null
  if (state.building || state.open || !state.compositions.length) {
    return <div role="status" className="flex items-center justify-center gap-2 text-sm text-muted-foreground"><Spinner />Loading…</div>
  }
  const { compositions } = state
  return (
    <EmptyState icon={Clapperboard} title="Choose a film" description={compositions.length > 12 ? `The menu above has all ${compositions.length}.` : undefined} action={
      <div className="flex max-w-96 flex-wrap justify-center gap-2">
        {byName(compositions).slice(0, 12).map(({ id }) => (
          <Button key={id} title={id} size="sm" className="max-w-full" onClick={() => void call('app.film.choose', { session, composition: id }).catch(failed("Couldn't open the film"))}>
            <span className="truncate">{id}</span>
          </Button>
        ))}
      </div>} />
  )
}
