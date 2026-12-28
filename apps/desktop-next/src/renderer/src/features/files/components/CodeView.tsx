import { useEffect, useMemo, useRef, useState } from 'react'
import type { Extension } from '@codemirror/state'
import { useQuery } from '@tanstack/react-query'
import { cn } from '@/lib/cn'
import { useIsIde } from '@/models/ide'
import { keyCaps } from '@/models/keys'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { useSessionRow } from '@/models/sessions'
import { useSettings } from '@/models/settings'
import { focusFile, openFile, type FileContent } from '@/models/workbench/files'
import { useBlame, useHeadText, useIsHere } from '@/models/workbench/head'
import { isProjectPlace, projectOfPlace } from '@/models/workbench/place'
import { call } from '@/services/platform'
import { Button, Tooltip } from '@/ui'
import { language, type Language, type ToolsState } from '../code/language'
import { type Compared, gitMarks } from '../code/marks'
import { HINT, maySend, PROBLEMS, suggestions, toggleSuggest, useSuggest } from '../code/suggest'
import { Editor, type EditorProps, languageWord } from './Editor'

const FORMAT = 'Alt+Shift+F'
const BUTTON = 'font-semibold text-xs!'

export interface CodeProps extends Omit<EditorProps, 'extra' | 'onLine' | 'onFormat'> {
  file: FileContent
  /** Where the buttons for this file go: the bar over it. */
  tools(buttons: React.ReactNode): React.ReactNode
}

/** The editor with what this computer knows about the file: what changed, who wrote it, and what its language server says. */
export function CodeView({ file, tools, ...editor }: CodeProps) {
  const { place, path, readOnly } = editor
  const here = useIsHere(place) && !path.startsWith('/') && !file.cut
  const row = useSessionRow(place)
  const project = isProjectPlace(place) ? projectOfPlace(place) : row?.project
  const ide = useIsIde(place)
  const wantsVim = useSettings((s) => s.vim)
  const word = languageWord(path)

  const head = useHeadText(place, path, file)
  const blame = useBlame(place, path, head)
  const [compared, setCompared] = useState<Compared>()
  const [line, setLine] = useState(1)
  const marks = useMemo(() => (typeof head === 'string' ? gitMarks(head, setCompared) : []), [head])

  // The same question as the trust dialog's, so a yes there starts the server here.
  const trusted = useQuery({ queryKey: ['folder', project], queryFn: () => call('local.folder', { project: project! }), enabled: here && !!project, retry: false }).data?.trusted === true
  const [state, setState] = useState<ToolsState>({ kind: 'none' })
  const server = useMemo<Language | undefined>(
    () =>
      here && word
        ? language({
            place,
            path,
            onState: setState,
            onOpen: (to) => {
              openFile(place, to.path, { line: to.line })
              focusFile(to.path)
            },
          })
        : undefined,
    // Trust: asked again once the answer is another one.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [here, word, place, path, trusted],
  )
  useEffect(() => server?.saved(file.text ?? ''), [server, file])

  const maySuggest = here && !!project && !!word && !readOnly && maySend(path)
  const suggest = useSuggest((all) => (project ? all[project] : undefined))
  const ghost = useMemo(() => (maySuggest && suggest?.on ? suggestions(project!, word) : []), [maySuggest, suggest?.on, project, word])

  const [vim, setVim] = useState<Extension>()
  const [mode, setMode] = useState('')
  const vimOn = ide && wantsVim && !readOnly
  useEffect(() => {
    if (!vimOn) return
    let over = false
    void import('../code/vim').then(({ vimKeys }) => over || setVim(vimKeys(setMode)))
    return () => {
      over = true
      setVim(undefined)
    }
  }, [vimOn])

  // Vim first: it reads the keys before the others do.
  const extra = useMemo(() => [vim ?? [], ghost, server?.extension ?? [], marks], [vim, ghost, server, marks])
  const formatting = useRef(false)
  const format = async () => {
    if (!server || formatting.current) return
    formatting.current = true
    const words = await server.format()
    formatting.current = false
    if (words) notify(words)
  }

  const formats = state.kind === 'on' && state.formats && !readOnly
  const at = compared?.was[line - 1]
  const commit = blame && at !== undefined && at >= 0 ? blame.commits[blame.lines[at] ?? -1] : undefined
  const wrote = !compared || at === undefined ? '' : at < 0 ? 'Uncommitted changes' : commit ? `${commit.author} · ${day(commit.time)} · ${commit.summary}` : blame === undefined ? '' : 'Blame unavailable'
  const off = state.kind === 'off' && project

  return (
    <div className="flex h-full min-h-0 flex-col">
      {tools(
        <>
          {formats && (
            <Tooltip label="Format the file" shortcut={keyCaps(FORMAT)}>
              <Button size="sm" variant="ghost" className={cn(BUTTON, 'text-muted-foreground!')} onClick={() => void format()}>
                Format
              </Button>
            </Tooltip>
          )}
          {maySuggest && (
            <Tooltip label={suggest?.on ? 'Stop AI suggestions in this project' : HINT}>
              <Button size="sm" variant="ghost" aria-label="AI suggestions" aria-pressed={!!suggest?.on} className={cn(BUTTON, suggest?.on ? 'bg-selected!' : 'text-muted-foreground!')} onClick={() => void toggleSuggest(project!)}>
                AI
              </Button>
            </Tooltip>
          )}
        </>,
      )}
      {maySuggest && (suggest?.checking || suggest?.problem) && (
        <p role="status" className="shrink-0 border-b border-border px-3 py-1 text-xs text-muted-foreground">
          {suggest.checking ? 'Checking your ChatGPT plan…' : PROBLEMS[suggest.problem!]}
        </p>
      )}
      <div className="min-h-0 flex-1">
        <Editor {...editor} extra={extra} onLine={setLine} onFormat={() => void format()} />
      </div>
      {vim && <div className="h-5.5 shrink-0 px-3 font-mono text-xs leading-5.5 whitespace-pre text-faint" aria-label="Vim mode">{mode}</div>}
      {(typeof head === 'string' || off) && (
        <footer className="flex h-6 shrink-0 items-center gap-3 border-t border-border px-3 text-xs text-muted-foreground">
          <span className="min-w-0 flex-1 truncate" title={wrote || undefined} aria-label="Show blame">
            {here || at === -1 ? wrote : ''}
          </span>
          {off && (
            <button type="button" className="focus-ring transition-state shrink-0 rounded-xs hover:text-foreground" onClick={() => openOverlay('folder-settings', { project })}>
              Trust this folder to use {state.server}
            </button>
          )}
        </footer>
      )}
    </div>
  )
}

/** `2026-12-24`, on this computer's calendar. */
function day(seconds: number) {
  const at = new Date(seconds * 1000)
  return [at.getFullYear(), at.getMonth() + 1, at.getDate()].map((part) => String(part).padStart(2, '0')).join('-')
}
