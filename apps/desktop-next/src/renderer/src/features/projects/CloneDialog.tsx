import { useEffect, useEffectEvent, useState } from 'react'
import { useAccount } from '@/models/account'
import { canClone, cloneRepository, showClone, useClone } from '@/models/clones'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input } from '@/ui'

type Props = OverlayProps<'clone-project'>

/** Clones a repository to this computer. `onFolder` is handed in: the folder picker belongs to the sidebar. */
export const CloneDialog = (props: Props) => (canClone() ? <Clone {...props} /> : <Help {...props} />)

function Clone({ source = '', onDone, close }: Props) {
  const [typed, setTyped] = useState(source)
  const [into, setInto] = useState<string>()
  const [id, setId] = useState<string>()
  const [starting, setStarting] = useState(false)
  const [refused, setRefused] = useState<string>()
  const clone = useClone(id)
  const busy = starting || clone?.state === 'running'
  const error = refused ?? (clone?.state === 'failed' ? (clone.error?.message ?? 'Couldn\'t clone the repository. Try again.') : undefined)

  useEffect(() => (id ? showClone(id) : undefined), [id])
  const project = clone?.state === 'done' ? clone.project : undefined
  const done = useEffectEvent((made: string) => {
    close()
    if (onDone) onDone(made)
    else navigate('home', { project: made })
  })
  useEffect(() => {
    if (project) done(project)
  }, [project])

  const start = async () => {
    if (busy || !typed.trim()) return
    setStarting(true)
    setRefused(undefined)
    setId(undefined)
    try {
      setId(await cloneRepository(typed.trim(), into))
    } catch (why) {
      setRefused((why as Error).message)
    }
    setStarting(false)
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Clone a repository"
      footer={
        <>
          <Button onClick={close}>{busy ? 'Hide' : 'Cancel'}</Button>
          <Button variant="primary" loading={busy} disabled={!typed.trim()} onClick={() => void start()}>
            {error ? 'Try again' : 'Clone'}
          </Button>
        </>
      }
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault()
          void start()
        }}
      >
        <FieldLabel label="Repository">
          <Input autoFocus={!source} aria-label="Repository" value={typed} disabled={busy} spellCheck={false} placeholder="owner/name, or its address" onChange={(event) => setTyped(event.target.value)} />
        </FieldLabel>
        <div className="flex items-center gap-3 text-sm">
          <div className="min-w-0 flex-1">
            <div className="font-medium">Folder</div>
            <div className="selectable truncate text-muted-foreground" title={into}>
              {into ?? 'Your home folder'}
            </div>
          </div>
          <Button size="sm" type="button" disabled={busy} onClick={() => void call('app.pickFolder').then((folder) => folder && setInto(folder))}>
            Change…
          </Button>
        </div>
        <div role="status" className="text-sm text-muted-foreground empty:hidden">
          {busy && (
            <>
              {clone?.stage || 'Starting'}
              {typeof clone?.percent === 'number' && <span className="tabular-nums"> · {clone.percent}%</span>}
            </>
          )}
        </div>
        {!busy && error && (
          <p role="alert" className="selectable text-sm break-words text-destructive">
            {error}
          </p>
        )}
        <button type="submit" hidden />
      </form>
    </Dialog>
  )
}

/** An engine that is older than the clone: what to do instead. */
function Help({ onFolder, close }: Props) {
  const signedIn = useAccount((s) => s.auth.status === 'signed-in')
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Clone a repository"
      description="This app can't clone repositories yet. Clone it in a terminal, then open the folder here."
      footer={
        <>
          {signedIn && (
            <Button variant="ghost" className="mr-auto" onClick={() => openOverlay('new-project', {})}>
              New cloud project instead
            </Button>
          )}
          <Button onClick={close}>Close</Button>
          <Button variant="primary" onClick={() => (close(), onFolder())}>
            Open the folder…
          </Button>
        </>
      }
    >
      <pre className="selectable rounded-control bg-well px-3 py-2 font-mono text-xs leading-5 break-all whitespace-pre-wrap text-foreground">git clone https://github.com/owner/repository.git</pre>
    </Dialog>
  )
}
