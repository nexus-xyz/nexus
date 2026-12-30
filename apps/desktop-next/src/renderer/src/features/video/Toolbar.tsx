import { useState } from 'react'
import { Download, X } from 'lucide-react'
import type { FilmState } from '@shared/contract'
import { isOpen } from '@/models/film/store'
import { Button, IconButton, Spinner } from '@/ui'
import { Ask, Reload } from './Empty'
import { Export, exportFilm } from './Export'
import { Films } from './Films'
import { Preview, Versions } from './Versions'

export function Toolbar({ state }: { state: FilmState }) {
  const { session, projects, compositions, building, exporting, showing } = state
  const ready = isOpen(state) && !state.asking
  if (!ready && projects.length < 2 && !compositions.length) return null
  return (
    <div className="flex h-10 shrink-0 items-center gap-1 border-b border-border px-2 text-sm">
      <Films state={state} />
      <div className="flex-1" />
      {ready && building && <span role="status" className="flex items-center gap-1.5 text-xs text-muted-foreground"><Spinner size={13} />Building…</span>}
      {ready && <Versions state={state} />}
      {ready && !showing && (
        <Button size="sm" icon={Download} title={state.problem ? 'Fix the error to export' : undefined} disabled={!!state.noExport || exporting?.state === 'working' || building || !!state.problem}
          onClick={() => exportFilm(session)}>Export MP4</Button>
      )}
    </div>
  )
}

function Notice({ text }: { text: string }) {
  const [hidden, dismiss] = useState(false)
  if (hidden) return null
  return (
    <div className="flex shrink-0 items-center gap-2 border-b border-border py-1 pr-2 pl-3 text-xs text-muted-foreground">
      <p role="status" title={text} className="flex-1 truncate">{text}</p>
      <IconButton label="Dismiss notice" icon={X} onClick={() => dismiss(true)} />
    </div>
  )
}

export function Status({ state }: { state: FilmState }) {
  const { session, exporting, problem, noExport } = state
  return (
    <>
      {state.showing && <Preview key={state.showing} state={state} />}
      {state.notice && <Notice key={JSON.stringify([session, state.project, state.notice])} text={state.notice} />}
      {problem && (
        <div role="alert" className="flex shrink-0 flex-wrap items-center gap-2 border-b border-border bg-lid px-3 py-2 text-sm">
          <div className="scroll-y selectable max-h-24 min-w-36 flex-1 break-words">
            <p className="font-medium text-destructive">{problem.kind === 'build' ? "Couldn't build the film" : "Couldn't play the film"}</p>
            {problem.at && <p className="font-mono text-xs">{problem.at.file}:{problem.at.line}:{problem.at.column}</p>}
            <p className="whitespace-pre-wrap">{problem.text}</p>
            {isOpen(state) && <p className="text-muted-foreground">Showing the last version that worked.</p>}
          </div>
          <Ask session={session} label="Ask the agent to fix it"
            draft={`Fix this error in the film: ${problem.at ? problem.at.file + ':' + problem.at.line + ' ' : ''}${problem.text}`} />
          <Reload session={session} />
        </div>
      )}
      {noExport && !state.none && <p className="px-3 py-1.5 text-xs break-words text-muted-foreground">{noExport}</p>}
      {exporting && <Export state={state} job={exporting} />}
    </>
  )
}
