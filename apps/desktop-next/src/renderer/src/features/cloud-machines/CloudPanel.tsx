import { useQuery } from '@tanstack/react-query'
import { Copy, Download, ExternalLink, FileText, Monitor } from 'lucide-react'
import { useState } from 'react'
import { portProblem, type SavedFile } from '@shared/rest/cloud'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Icon, IconButton, Input, Spinner } from '@/ui'
import { useMachine, useMachines } from './machines'

const open = (url: Promise<{ url: string }>, what: string) => void url.then(({ url }) => call('app.openExternal', { url })).catch(failed(what))
const sizeOf = (bytes: number) => (bytes < 1024 ? `${bytes} B` : bytes < 1024 ** 2 ? `${Math.round(bytes / 1024)} KB` : `${(bytes / 1024 ** 2).toFixed(1)} MB`)

/** Its machine's screen, a port of it, and the files the agent saved. */
export function CloudPanel({ session }: { session: string }) {
  const machines = useMachines()
  const machine = useMachine(session)
  const running = machine?.state === 'ready'
  return (
    <>
      {machines.isPending ? (
        <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
          <Spinner size={14} /> Checking the machine…
        </p>
      ) : machines.isError && machines.data === undefined ? (
        <div role="alert" className="flex items-center justify-between gap-2 text-sm">
          Couldn&apos;t load the machine.
          <Button size="sm" onClick={() => void machines.refetch()}>Try again</Button>
        </div>
      ) : running ? (
        <Running machine={machine.id} />
      ) : machine?.state === 'gone' ? (
        <p className="text-sm">The machine was deleted. Start a new session to continue.</p>
      ) : machine?.state === 'failed' ? (
        <p className="text-sm">This cloud machine stopped working.</p>
      ) : (
        <div className="text-sm">
          <p className="text-foreground">{machine?.state === 'sleeping' ? 'The cloud machine is asleep' : machine?.state === 'stopping' ? 'The cloud machine is going to sleep' : machine ? "The cloud machine isn't running yet" : 'This session has no cloud machine'}</p>
          {machine && <p className="text-muted-foreground">You can see its ports and desktop once it&apos;s running.</p>}
        </div>
      )}
      <Files session={session} />
    </>
  )
}

function Running({ machine }: { machine: string }) {
  const [port, setPort] = useState('')
  const problem = port ? portProblem(Number(port)) : ''
  const ready = !!port && !problem
  const link = () => call('cloud.link', { machine, port: Number(port) })
  const copy = () =>
    void link()
      .then(async ({ url }) => {
        await navigator.clipboard.writeText(url)
        notify(`Link copied. Anyone with the link can open port ${port}.`)
      })
      .catch(failed("Couldn't create the link"))
  return (
    <section aria-label="Ports" className="flex flex-col gap-2">
      <Button onClick={() => open(call('cloud.link', { machine }), "Couldn't open the desktop")}>
        <Icon icon={Monitor} size={14} /> View desktop
      </Button>
      <p className="-mt-1 text-xs text-muted-foreground">Opens in your browser.</p>
      <form
        className="flex items-center gap-1"
        onSubmit={(event) => {
          event.preventDefault()
          if (ready) open(link(), "Couldn't open the port")
        }}
      >
        <Input aria-label="Port" inputMode="numeric" placeholder="Port, such as 3000" value={port} onChange={(event) => setPort(event.target.value.trim())} />
        <IconButton type="submit" icon={ExternalLink} label="Preview" disabled={!ready} />
        <IconButton type="button" icon={Copy} label="Copy a share link" disabled={!ready} onClick={copy} />
      </form>
      {problem && <p className="text-xs text-muted-foreground">{problem}</p>}
    </section>
  )
}

function Files({ session }: { session: string }) {
  const files = useQuery({ queryKey: ['cloud-files', session], queryFn: () => call('cloud.files', { session }), retry: false })
  if (files.data === null) return null
  const get = (file: SavedFile) => open(call('cloud.file', { session, file: file.id }), "Couldn't download the file")
  return (
    <section aria-label="Files" className="flex flex-col gap-1 border-t border-ring-panel pt-2">
      <h3 className="text-xs text-muted-foreground">Files</h3>
      {files.isPending ? (
        <p role="status" className="text-sm text-muted-foreground">
          Loading files…
        </p>
      ) : files.isError ? (
        <p role="alert" className="flex items-center gap-2 text-sm text-muted-foreground">
          <span className="min-w-0 flex-1 break-words">{files.error.message}</span>
          <Button size="sm" onClick={() => void files.refetch()}>
            Check again
          </Button>
        </p>
      ) : files.data.length === 0 ? (
        <p className="text-sm text-muted-foreground">Files your agent saves in ~/outputs show here. They&apos;re kept when the machine sleeps.</p>
      ) : (
        files.data.map((file) => {
          const name = file.path.replace(/^outputs\//, '')
          return (
            <div key={file.id} className="flex items-center gap-2 text-sm">
              <Icon icon={FileText} size={14} className="shrink-0 text-icon" />
              <span className="min-w-0 flex-1 truncate" title={name}>
                {name}
              </span>
              <span className="shrink-0 text-xs text-faint">{sizeOf(file.size)}</span>
              <IconButton size="sm" icon={Download} label={`Download ${name}`} onClick={() => get(file)} />
            </div>
          )
        })
      )}
    </section>
  )
}
