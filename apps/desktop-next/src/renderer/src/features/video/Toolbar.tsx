import { useState } from 'react'
import { ChevronDown, Download, Folder, X } from 'lucide-react'
import type { FilmState } from '@shared/contract'
import { isOpen } from '@/models/film/store'
import { failed } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuTrigger, Spinner } from '@/ui'
import { Ask, Reload } from './Empty'
import { Export, exportFilm } from './Export'
import { Preview, show, Versions } from './Versions'

export function Toolbar({ state }: { state: FilmState }) {
  const { session, projects, project, compositions, open, building, exporting, showing } = state
  const ready = isOpen(state)
  if (!ready && projects.length < 2 && !compositions.length) return null
  const choose = (next: { project: string } | { composition: string }) => {
    if ('composition' in next && next.composition === open?.id) {
      if (showing) show(session, null)
      return
    }
    void call('app.film.choose', { session, ...next }).catch(failed("Couldn't open the film"))
  }
  return (
    <div className="flex h-10 shrink-0 items-center gap-1 border-b border-border px-2 text-sm">
      {projects.length > 1 && (
        <Menu>
          <MenuTrigger asChild><IconButton icon={Folder} label="Choose project" /></MenuTrigger>
          <MenuContent className="max-w-80">
            {projects.map(({ name, path }) => (
              <MenuCheckItem key={path} checked={path === project} detail={path || undefined} onSelect={() => choose({ project: path })}>{name}</MenuCheckItem>
            ))}
          </MenuContent>
        </Menu>
      )}
      {compositions.length > 1 || (!open && compositions.length) ? (
        <Menu>
          <MenuTrigger asChild>
            <Button size="sm" variant="ghost" className="min-w-0 shrink! px-1.5!">
              <span className="truncate">{open?.id ?? 'Choose a film'}</span><Icon icon={ChevronDown} size={14} />
            </Button>
          </MenuTrigger>
          <MenuContent className="max-w-80">
            {compositions.map(({ id }) => (
              <MenuCheckItem key={id} checked={open?.id === id} onSelect={() => choose({ composition: id })}>{id}</MenuCheckItem>
            ))}
          </MenuContent>
        </Menu>
      ) : <span className="truncate px-1.5 font-medium">{open?.id ?? projects.find((p) => p.path === project)?.name}</span>}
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
