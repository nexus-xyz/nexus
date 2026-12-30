import { useEffect, type KeyboardEvent, type ReactElement, useRef, useState } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { prepare } from '@/features/pdf'
import { useServerOf } from '@/models/sessions'
import { useGit } from '@/models/workbench/changes'
import { isPdfPath } from '@/models/workbench/files'
import { keepPlace, placeOf } from '@/models/places'
import { Folder, FolderOpen } from 'lucide-react'
import type { ChangeStatus } from '@shared/nexus-kit/protocol/types'
import { cn } from '@/lib/cn'
import type { Row } from '../tree'
import { signOf } from './signs'
import { failed, notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { keeps, uncommittedDiff } from '@/models/workbench/discard'
import { Chevron, ContextMenu, ContextMenuItem, ContextMenuSeparator, Icon } from '@/ui'

const ROW_HOVER_PREPARE_MS = 65

const LETTERS: Record<string, [string, string]> = { added: ['A', 'text-success'], untracked: ['U', 'text-success'], deleted: ['D', 'text-destructive'], modified: ['M', 'text-waiting'], renamed: ['R', 'text-waiting'] }

export interface TreeProps {
  session: string
  rows: Row[]
  selected?: string
  status?: ReadonlyMap<string, ChangeStatus>
  /** Folders with something changed in them. */
  folders?: ReadonlySet<string>
  onToggle(path: string): void
  /** A click looks at a file; a double click or Enter keeps it open. */
  onOpen(path: string, pin: boolean): void
}

/** The folder's files. Only the rows on screen are drawn. */
export function Tree({ session, rows, selected, status, folders, onToggle, onOpen }: TreeProps) {
  const scroll = useRef<HTMLDivElement>(null)
  const folder = useGit(session).data?.folder
  const local = useServerOf(session) === 'local'
  const pressed = useRef<string>(undefined)
  const hover = useRef<ReturnType<typeof setTimeout>>(undefined)
  useEffect(() => () => clearTimeout(hover.current), [session, rows])
  const [at, setAt] = useState(0)
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtual = useVirtualizer({ count: rows.length, getScrollElement: () => scroll.current, estimateSize: () => 26, overscan: 12 })
  const here = Math.min(at, rows.length - 1)
  const range = virtual.range
  const stop = range && (here < range.startIndex || here > range.endIndex) ? range.startIndex : here
  // It opens where the person was. A folder's rows come when its folder was read, so it waits for that one.
  const [was, setWas] = useState(() => placeOf(session).tree)
  useEffect(() => {
    const index = was === undefined ? -1 : rows.findIndex((row) => row.node.path === was)
    if (index < 0) return
    virtual.scrollToIndex(index, { align: 'start' })
    setWas(undefined)
  }, [rows, was, virtual])
  const scrolled = () => {
    const top = scroll.current?.scrollTop ?? 0
    keepPlace(session, { tree: top > 0 ? rows[virtual.getVirtualItemForOffset(top)?.index ?? 0]?.node.path : undefined })
  }

  const go = (index: number) => {
    const next = Math.max(0, Math.min(index, rows.length - 1))
    setAt(next)
    virtual.scrollToIndex(next)
    requestAnimationFrame(() => scroll.current?.querySelector<HTMLElement>(`[data-index="${next}"]`)?.focus())
  }
  const keys = (e: KeyboardEvent) => {
    const row = rows[here]
    if (!row) return
    if (e.key === 'ArrowDown') go(here + 1)
    else if (e.key === 'ArrowUp') go(here - 1)
    else if (e.key === 'Home') go(0)
    else if (e.key === 'End') go(rows.length - 1)
    else if (e.key === 'ArrowRight' && row.node.folder) {
      if (row.open) go(here + 1)
      else onToggle(row.node.path)
    } else if (e.key === 'ArrowLeft') {
      if (row.open) onToggle(row.node.path)
      else
        go(
          rows.findLastIndex((one, i) => i < here && one.depth < row.depth),
        )
    } else if (e.key === 'Enter' && !row.node.folder) onOpen(row.node.path, true)
    else return
    e.preventDefault()
    e.stopPropagation()
  }

  return (
    <div ref={scroll} onScroll={scrolled} onWheel={() => setWas(undefined)} onPointerDown={() => setWas(undefined)} role="tree" aria-label="Files" className="scroll-y h-full overflow-y-auto py-1" onKeyDown={keys}>
      <div className="relative" style={{ height: virtual.getTotalSize() }}>
        {virtual.getVirtualItems().map((item) => {
          const { node, depth, open } = rows[item.index]!
          const pdf = !node.folder && isPdfPath(node.path)
          const mark = LETTERS[status?.get(node.path) ?? '']
          const Sign = node.folder ? (open ? FolderOpen : Folder) : signOf(node.name)
          const gone = status?.get(node.path) === 'deleted'
          return (
            <FileMenu key={node.path} session={session} path={node.path} status={node.folder ? undefined : status?.get(node.path)} folder={node.folder} onOpen={() => onOpen(node.path, true)}>
            <button
              type="button"
              role="treeitem"
              data-index={item.index}
              aria-level={depth + 1}
              aria-expanded={node.folder ? open : undefined}
              aria-selected={selected === node.path}
              tabIndex={item.index === stop ? 0 : -1}
              onFocus={() => setAt(item.index)}
              title={node.path}
              onPointerEnter={pdf ? (event) => {
                const row = event.currentTarget
                clearTimeout(hover.current)
                hover.current = setTimeout(() => {
                  const pane = row.closest<HTMLElement>('[data-files-pane]')
                  const width = pane?.querySelector<HTMLElement>('[data-file-view]')?.clientWidth ?? pane?.clientWidth
                  const file = local && folder ? (node.path.startsWith('/') ? node.path : folder + '/' + node.path) : session + '/' + node.path
                  if (width) prepare(session, node.path, width, file)
                }, ROW_HOVER_PREPARE_MS)
              } : undefined}
              onPointerLeave={() => clearTimeout(hover.current)}
              onPointerCancel={() => { pressed.current = undefined }}
              onPointerDown={(event) => {
                clearTimeout(hover.current)
                pressed.current = undefined
                if (!pdf || event.currentTarget.draggable || event.button !== 0 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
                pressed.current = node.path
                setAt(item.index)
                onOpen(node.path, false)
              }}
              onClick={() => {
                if (pressed.current === node.path) {
                  pressed.current = undefined
                  return
                }
                setAt(item.index)
                if (!node.folder) onOpen(node.path, false)
                // An ignored folder is not listed, so there is nothing to open.
                else if (!node.ignored) onToggle(node.path)
              }}
              onDoubleClick={() => !node.folder && onOpen(node.path, true)}
              className={cn('transition-state absolute inset-x-1 flex h-[26px] items-center gap-1 rounded-sm pr-2 text-left text-sm hover:bg-hover', selected === node.path && 'bg-selected', node.ignored && 'opacity-50')}
              style={{ top: item.start, paddingLeft: 8 + depth * 14 }}
            >
              <span className="flex size-3.5 shrink-0 items-center text-muted-foreground">{node.folder && !node.ignored && <Chevron open={open} />}</span>
              <Icon icon={Sign} size={14} className="text-icon" />
              <span className={cn('ml-0.5 min-w-0 flex-1 truncate', gone && 'text-faint line-through')}>{node.name}</span>
              {node.folder && folders?.has(node.path) && <span aria-label="Changes inside" className="size-1 shrink-0 rounded-full bg-waiting" />}
              {mark && (
                <span className={cn('shrink-0 text-xs font-medium', mark[1])} aria-label={status!.get(node.path)}>
                  {mark[0]}
                </span>
              )}
            </button>
            </FileMenu>
          )
        })}
      </div>
    </div>
  )
}

/** A right click on a file or a folder of the tree. */
function FileMenu({ session, path, status, folder, onOpen, children }: { session: string; path: string; status?: ChangeStatus; folder?: boolean; onOpen(): void; children: ReactElement }) {
  const discard = () =>
    uncommittedDiff(session, path).then((diff) => {
      const why = diff && keeps(diff)
      if (diff && !why) return openOverlay('discard', { session, diff, back: 'at the last commit' })
      notify('Nothing was discarded', { description: why ? `${why}: it can't be restored here.` : 'The file has no uncommitted changes.' })
    }, failed("Couldn't load the changes"))
  return (
    <ContextMenu
      content={
        <>
          {!folder && <ContextMenuItem onSelect={onOpen}>Open</ContextMenuItem>}
          <ContextMenuItem onSelect={() => void navigator.clipboard.writeText(path).then(() => notify('Path copied.'), failed("Couldn't copy"))}>Copy path</ContextMenuItem>
          {(status === 'modified' || status === 'deleted') && (
            <>
              <ContextMenuSeparator />
              <ContextMenuItem destructive onSelect={() => void discard()}>
                {status === 'deleted' ? 'Restore file…' : 'Discard changes…'}
              </ContextMenuItem>
            </>
          )}
        </>
      }
    >
      {children}
    </ContextMenu>
  )
}
