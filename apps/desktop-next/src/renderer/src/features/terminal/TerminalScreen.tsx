import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { cn } from '@/lib/cn'
import { selectField } from '@/lib/selectField'
import { ChevronDown, ChevronUp, ClipboardPaste, Copy, Eraser, MessageSquarePlus, X } from 'lucide-react'
import { ADD_KEYS } from '@/models/ide'
import { platform } from '@/services/platform'
import { keyCaps, keysLabel } from '@/models/keys'
import { addSelection, offerSelection } from '@/models/workbench/selection'
import { useLayouts, groupName } from '@/models/workbench/terminals'
import { notify } from '@/models/notices'
import { ContextMenu, ContextMenuItem, ContextMenuSeparator, IconButton, Input } from '@/ui'
import { fontReady, passes, type Screen, screenOf } from './screens'

export interface TerminalScreenProps {
  session: string
  terminal: string
  /** Only shows: no keys go in. */
  readOnly?: boolean
  autoFocus?: boolean
  onFocus?(): void
  /** Enter on a shell that ended. */
  onRestart?(): void
}

/** Read the selection when the menu opens, not when the terminal last rendered. */
function CopySelection({ screen }: { screen: Screen }) {
  const text = screen.term.getSelection()
  return (
    <ContextMenuItem icon={Copy} disabled={!text} onSelect={() => void navigator.clipboard.writeText(text)}>
      Copy
    </ContextMenuItem>
  )
}

/** One terminal's screen, with search and a menu. */
export function TerminalScreen(props: TerminalScreenProps) {
  return <One key={`${props.session}/${props.terminal}`} {...props} />
}

function One({ session, terminal, readOnly = false, autoFocus, onFocus, onRestart }: TerminalScreenProps) {
  const host = useRef<HTMLDivElement>(null)
  const restart = useRef<HTMLButtonElement>(null)
  const [screen] = useState(() => screenOf(session, terminal, readOnly))
  const [finding, setFinding] = useState(false)
  const ended = useSyncExternalStore(screen.onEnded, screen.ended)

  useEffect(() => {
    const place = host.current!
    place.append(screen.element)
    const watch = new ResizeObserver(() => screen.fit())
    watch.observe(place)
    void fontReady().then(screen.fit)
    return () => {
      watch.disconnect()
      screen.element.remove()
    }
  }, [screen])
  useEffect(() => void screenOf(session, terminal, readOnly), [session, terminal, readOnly])
  useEffect(() => {
    if (autoFocus)
      void fontReady().then(() => {
        // A keyboard switch between tabs leaves the arrows on the tab strip.
        if (!host.current || host.current.closest('[data-terminals]')?.querySelector('[role="tab"]:focus-visible')) return
        screen.fit()
        screen.term.focus()
      })
  }, [screen, autoFocus])
  useEffect(() => {
    if (ended !== undefined && screen.element.contains(document.activeElement)) restart.current?.focus()
  }, [ended, screen])

  useEffect(
    () =>
      offerSelection({
        place: session,
        kind: 'terminal',
        focused: () => screen.element.contains(document.activeElement),
        read: () => {
          const text = screen.term.getSelection().trimEnd()
          const groups = useLayouts.getState()[session]?.groups ?? []
          const at = groups.findIndex((group) => group.terminals.includes(terminal))
          return text.trim() ? { text, label: `Terminal output · ${groups[at] ? groupName(groups[at], at) : 'Terminal'}` } : undefined
        },
      }),
    [session, terminal, screen],
  )

  const paste = () =>
    navigator.clipboard.readText().then(
      (text) => screen.term.paste(text),
      () => notify(`Paste with ${keysLabel(platform().os === 'mac' ? 'Mod+V' : 'Mod+Shift+V')}`, { description: "Nexus doesn't have access to the clipboard here." }),
    )

  return (
    <div
      className="@container relative flex min-h-0 min-w-0 flex-1 flex-col bg-well"
      onFocus={onFocus}
      onKeyDown={(e) => {
        if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.code === 'KeyF') {
          e.preventDefault()
          setFinding(true)
          selectField('Find in terminal')
        }
        // Keys of the terminal never reach the app, such as Esc, which would stop the agent. Those of the panel do.
        if (!passes(e.nativeEvent)) e.stopPropagation()
      }}
    >
      {finding && <Find screen={screen} onClose={() => (setFinding(false), screen.term.focus())} />}
      <ContextMenu
        content={
          <>
            <CopySelection screen={screen} />
            <ContextMenuItem
              icon={MessageSquarePlus}
              keys={keyCaps(ADD_KEYS)}
              onSelect={() => {
                screen.term.focus()
                addSelection(session)
              }}
            >
              Add to the session
            </ContextMenuItem>
            {!readOnly && (
              <ContextMenuItem icon={ClipboardPaste} onSelect={() => void paste()}>
                Paste
              </ContextMenuItem>
            )}
            <ContextMenuSeparator />
            <ContextMenuItem icon={Eraser} onSelect={() => screen.term.clear()}>
              Clear
            </ContextMenuItem>
          </>
        }
      >
        <div ref={host} className="min-h-0 flex-1 overflow-hidden py-2 pl-3" />
      </ContextMenu>
      {ended !== undefined && onRestart && (
        <button ref={restart} type="button" onClick={onRestart} className="transition-state shrink-0 border-t border-border px-3 py-1.5 text-left text-xs text-muted-foreground hover:bg-hover">
          {ended === null ? 'The terminal ended.' : ended === 0 ? 'It finished.' : `It exited with code ${ended}.`} Press Enter to start a new one.
        </button>
      )}
    </div>
  )
}

function Find({ screen, onClose }: { screen: Screen; onClose(): void }) {
  const [needle, setNeedle] = useState('')
  const [found, setFound] = useState(true)
  const [below, setBelow] = useState(false)
  const look = (text: string, back = false) => {
    const match = !!text && (back ? screen.search.findPrevious(text) : screen.search.findNext(text))
    setFound(!text || match)
    const start = match && screen.term.getSelectionPosition()?.start
    // Keep the buttons still between matches unless the panel would cover the selected rows.
    if (!start) return
    const row = start.y - screen.term.buffer.active.viewportY
    if (row < 2) setBelow(true)
    else if (row >= screen.term.rows - 2) setBelow(false)
  }
  return (
    <div className={cn('absolute right-3 z-20 flex max-w-[calc(100%_-_--spacing(6))] items-center gap-1 @max-xs:flex-wrap rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu', below ? 'bottom-1' : 'top-1')}>
      <Input
        autoFocus
        aria-label="Find in terminal"
        onFocus={(e) => e.currentTarget.select()}
        placeholder="Find"
        value={needle}
        onChange={(e) => {
          setNeedle(e.target.value)
          look(e.target.value)
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') look(needle, e.shiftKey)
          else if (e.key === 'Escape') onClose()
          else return
          e.preventDefault()
        }}
        aria-invalid={!found}
        className="h-7 w-44 min-w-0 text-sm @max-xs:w-full"
      />
      <span role="status" className="shrink-0 text-xs text-muted-foreground empty:hidden">{!found && 'No matches'}</span>
      <IconButton size="sm" icon={ChevronUp} label="Previous match" onClick={() => look(needle, true)} />
      <IconButton size="sm" icon={ChevronDown} label="Next match" onClick={() => look(needle)} />
      <IconButton size="sm" icon={X} label="Close find" onClick={onClose} />
    </div>
  )
}
