import { X } from 'lucide-react'
import type { FilmExport, FilmState } from '@shared/contract'
import { inSession } from '@/models/change'
import { failed } from '@/models/notices'
import { samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { Button, IconButton } from '@/ui'

const useDismissed = scopedStore<Record<string, string>>(() => ({}))

export function exportFilm(session: string) {
  void call('app.film.export', { session }).catch(failed("Couldn't export the video"))
}

async function reveal({ session, project }: FilmState, file: string) {
  const same = samePerson()
  const { folder } = await inSession(session, 'getSessionGit', {})
  if (!same()) return
  if (!folder || project === null) throw new Error("Couldn't find the project folder.")
  const path = folder.replace(/\/$/, '') + '/' + (project ? project + '/' : '') + file
  await call('app.showInFolder', { path })
}

export function Export({ state, job }: { state: FilmState; job: FilmExport }) {
  const { session } = state
  const dismissed = useDismissed((all) => all[session])
  const working = job.state === 'working'
  if (job.state === 'cancelled' || (!working && job.id === dismissed)) return null
  const percent = Math.round(job.part * 100)
  return (
    <div role={working ? undefined : 'status'} className="flex shrink-0 items-center gap-2 border-b border-border px-3 py-1.5 text-sm">
      {working ? <>
        {/* Remotion gets a browser of its own before a project's first export, and says nothing we can count. */}
        <span className="tabular-nums">{percent ? `Exporting ${percent}%` : 'Preparing… The first export can take a minute.'}</span>
        <div role="progressbar" aria-label="Exporting video" aria-valuenow={percent} className="h-1 flex-1 overflow-hidden rounded-full bg-muted">
          <div className="h-full bg-primary" style={{ width: `${percent}%` }} />
        </div>
        <IconButton icon={X} label="Cancel export" onClick={() => void call('app.film.cancelExport', { session, id: job.id }).catch(failed("Couldn't cancel the export"))} />
      </> : <>
        {job.state === 'done' ? <>
          <p className="selectable min-w-0 flex-1 break-all">Saved to {job.file}</p>
          <Button size="sm" onClick={() => void reveal(state, job.file).catch(failed("Couldn't show the file"))}>Show in folder</Button>
        </> : <>
          <p className="scroll-y selectable max-h-20 min-w-0 flex-1 break-words text-destructive">Couldn't export the video. {job.text}</p>
          <Button size="sm" disabled={!!state.problem || !!state.noExport || !!state.showing || state.building} onClick={() => exportFilm(session)}>Try again</Button>
        </>}
        <IconButton icon={X} label="Dismiss" onClick={() => useDismissed.setState({ [session]: job.id })} />
      </>}
    </div>
  )
}
