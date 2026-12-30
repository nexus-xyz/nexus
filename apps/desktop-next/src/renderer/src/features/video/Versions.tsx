import { History, TriangleAlert, Undo2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { FilmChange, FilmState, FilmVersion } from '@shared/contract'
import { showHidden } from '@shared/links'
import { failed, notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { Button, Dialog, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from '@/ui'
import { useAim } from '@/ui/aim'
import { focusStage } from './keys'

function undo(session: string) {
  const current = samePerson()
  void call('app.film.undoRestore', { session }).then(({ done, text }) => {
    if (!current()) return
    notify(done ? 'Restore undone' : "Couldn't undo the restore", { description: text ?? undefined, tone: done ? 'success' : 'error' })
  }, failed("Couldn't undo the restore"))
}

function Restore({ session, version, close }: { session: string; version: FilmVersion; close(): void }) {
  const [files, setFiles] = useState<FilmChange[]>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const aim = useAim(files ? version.id : undefined, !!files?.length && !busy && !error)
  useEffect(() => {
    let active = true
    void call('app.film.changes', { session, version: version.id }).then(
      (changes) => active && setFiles(changes),
      () => active && setError("Couldn't load the changed files. Close this dialog and try again."),
    )
    return () => { active = false }
  }, [session, version.id])
  const restore = async () => {
    if (!files?.length || busy || error) return
    setBusy(true)
    const current = samePerson()
    try {
      const { done, text } = await call('app.film.restore', { session, version: version.id, seen: files.map((file) => file.path) })
      if (!current()) return
      if (!done) return setError(text || 'Files changed. Close this dialog and review the changes again.')
      close()
      notify(`Restored Version ${version.number}`, { action: { label: 'Undo', run: () => undo(session) } })
    } catch {
      setError("Couldn't restore this version. Close this dialog and review the files again.")
    } finally {
      setBusy(false)
    }
  }
  return (
    <Dialog open onOpenChange={(open) => !open && !busy && close()} title={`Restore Version ${version.number}?`}
      description="Nexus saves the current version first. Restoring replaces the files below, including changes made outside Nexus."
      cancel="Cancel" footer={<Button variant="primary" loading={busy} disabled={!files?.length || !!error} {...aim(() => void restore())}>Restore version</Button>}>
      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      {!files && !error && <p role="status">Loading…</p>}
      {files?.length === 0 && <p>No files would change.</p>}
      <ul className="flex flex-col gap-2 text-sm">
        {files?.map(({ path, how, outside }) => (
          <li key={path} className="flex gap-3">
            <span className="w-14 shrink-0 text-muted-foreground">{{ write: 'Replace', delete: 'Delete', add: 'Add' }[how]}</span>
            <div className="min-w-0"><bdi className="selectable font-mono break-all whitespace-pre-wrap">{showHidden(path)}</bdi>
              {outside && <p className="flex items-center gap-1 text-foreground"><Icon icon={TriangleAlert} size={14} className="text-warning" />Changed since the last version</p>}
            </div>
          </li>
        ))}
      </ul>
    </Dialog>
  )
}

export function show(session: string, version: string | null) {
  void call('app.film.showVersion', { session, version }).catch(failed("Couldn't open this version"))
  requestAnimationFrame(() => focusStage(session))
}

export function Preview({ state }: { state: FilmState }) {
  const { session, showing } = state
  const [review, setReview] = useState(false)
  const shown = state.versions.find((one) => one.id === showing)
  if (!showing) return null
  return (
    <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-border bg-lid px-3 py-2 text-sm">
      <span className="min-w-40 flex-1">{shown ? `Viewing Version ${shown.number}.` : 'Viewing an earlier version.'} Your files are unchanged.{shown?.can === 'play' && ' You can play it, but not restore it.'}</span>
      <Button size="sm" onClick={() => show(session, null)}>Back to current</Button>
      {shown?.can === 'restore' && !state.noExport && <>
        <Button size="sm" variant="primary" onClick={() => setReview(true)}>Restore version…</Button>
        {review && <Restore session={session} version={shown} close={() => {
          setReview(false)
          requestAnimationFrame(() => focusStage(session))
        }} />}
      </>}
    </div>
  )
}

export function Versions({ state }: { state: FilmState }) {
  const { session, showing, versions, open } = state
  const [review, setReview] = useState<FilmVersion>()
  const list = versions.filter((one) => one.composition === open?.id).sort((a, b) => b.number - a.number)
  // With nothing to compare it with, the hint would read as a fault.
  const some = list.some((one) => one.can === 'restore')
  return (
    <>
      <Menu>
        <MenuTrigger asChild><IconButton label="Versions" icon={History} /></MenuTrigger>
        <MenuContent align="end">
          <MenuCheckItem checked={!showing} onSelect={() => show(session, null)}>Current version</MenuCheckItem>
          {list.map((one) => one.filesOnly && one.can === 'restore' ? (
            <MenuItem key={one.id} movesFocus disabled={!!state.noExport} onSelect={() => setReview(one)}
              detail={new Date(one.at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}>
              Restore Version {one.number}…
            </MenuItem>
          ) : (
            <MenuCheckItem key={one.id} checked={one.id === showing} disabled={one.can === 'nothing'}
              detail={new Date(one.at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}
              hint={one.can === 'nothing' ? 'Unavailable' : one.can === 'play' && some ? 'Preview only' : undefined} onSelect={() => show(session, one.id)}>
              Version {one.number}
            </MenuCheckItem>
          ))}
          {list.some((one) => one.canUndo) && !state.noExport && <>
            <MenuSeparator />
            <MenuItem icon={Undo2} onSelect={() => undo(session)}>Undo restore</MenuItem>
          </>}
        </MenuContent>
      </Menu>
      {review && review.composition === open?.id && <Restore session={session} version={review} close={() => setReview(undefined)} />}
    </>
  )
}
