import { X } from 'lucide-react'
import { useState } from 'react'
import { updateNow } from '@/models/connection'
import { failed } from '@/models/notices'
import type { LocalProblem, LocalUpdate } from '@shared/contract'
import { UPDATE_NOW, waitsWords } from '@shared/engineUpdate'
import { call } from '@/services/platform'
import { Button, IconButton, Pill } from '@/ui'
import { DOWNLOAD, problemWords } from './words'

// What is seldom there, so it is not in the page's first load.

/** A new version waits for what still works here, and comes by itself. `closed`: the app is too new to show those sessions. `dismiss`: hides the line. */
export function UpdateWaits({ update, closed, dismiss }: { update: LocalUpdate; closed: boolean; dismiss?: () => void }) {
  const [pressed, setPressed] = useState(false)
  const press = () => {
    setPressed(true)
    void updateNow()
      .catch(failed("Couldn't update Nexus"))
      .finally(() => setPressed(false))
  }
  return (
    <Pill role="status" className="py-2 pr-2">
      <div className="min-w-0 flex-1">
        <p className="text-foreground">{waitsWords(update)}</p>
        <p className="mt-0.5 text-secondary">
          {closed && 'Sessions on this computer are back after that. '}
          {UPDATE_NOW}
        </p>
      </div>
      <Button size="sm" loading={pressed} onClick={press}>
        Update now
      </Button>
      {dismiss && <IconButton size="sm" icon={X} label="Dismiss" onClick={dismiss} />}
    </Pill>
  )
}

export function Problem({ problem, trying, again, retry }: { problem: LocalProblem; trying: boolean; again: boolean; retry(): void }) {
  const [open, setOpen] = useState(false)
  const { words, folder, help } = problemWords(problem)
  const show = (path: string) => void call('app.showInFolder', { path }).catch(failed("Couldn't show it"))
  return (
    <section role="alert" aria-label="Nexus didn't start on this computer" className="animate-arrive flex flex-col gap-2 rounded-lg bg-card p-3 text-left text-sm ring-1 ring-ring-panel">
      <div className="px-1">
        <p className="text-foreground">Nexus couldn&apos;t start on this computer</p>
        <p className="mt-0.5 text-secondary">
          {words}
          {folder && <code className="selectable mt-1 block font-hint break-all">{folder}</code>}
        </p>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="ghost" size="sm" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'Hide details' : 'Show details'}
        </Button>
        <span className="flex-1 text-muted-foreground" role="status">
          {trying ? 'Starting it again…' : again ? 'Still not working.' : ''}
        </span>
        {help === 'get-nexus' && (
          <Button size="sm" variant="primary" onClick={() => void call('app.openExternal', { url: DOWNLOAD }).catch(failed("Couldn't open the browser"))}>
            Get Nexus
          </Button>
        )}
        {help === 'show-folder' && folder && (
          <Button size="sm" variant="primary" onClick={() => show(folder)}>
            Show in folder
          </Button>
        )}
        <Button size="sm" variant={help ? 'secondary' : 'primary'} loading={trying} onClick={retry}>
          Try again
        </Button>
      </div>
      {open && (
        <>
          <pre className="selectable max-h-40 overflow-auto rounded-md bg-well p-2 font-mono text-xs whitespace-pre-wrap break-all text-muted-foreground">{problem.details || 'The log is empty.'}</pre>
          <Button variant="ghost" size="sm" className="self-start" onClick={() => show(problem.log)}>
            Show the log file
          </Button>
        </>
      )}
    </section>
  )
}
