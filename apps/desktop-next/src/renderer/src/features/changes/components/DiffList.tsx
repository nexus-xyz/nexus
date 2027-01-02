import { type KeyboardEvent, memo, type PointerEvent, type ReactElement, useEffect, useMemo, useRef, useState } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { keepPlace, placeOf } from '@/models/places'
import { ArrowRight, ChevronDown, ChevronUp, MessageSquarePlus, Undo2, X } from 'lucide-react'
import type { FileDiff } from '@shared/nexus-kit/protocol/types'
import { botKey } from '@shared/botNews'
import { addToDraft } from '@/models/drafts'
import { botAt } from '@/models/ide'
import { addComment, commentText, rangeLabel, setWriting, useWriting } from '@/models/workbench/comments'
import { keeps } from '@/models/workbench/discard'
import { openFile } from '@/models/workbench/files'
import { openOverlay } from '@/models/overlay'
import { openTool } from '@/models/pane'
import { failed, notify } from '@/models/notices'
import { setCommenting } from '@/models/workbench/follow'
import { cn } from '@/lib/cn'
import { languageOf } from '@/lib/language'
import { Button, Chevron, ContextMenu, ContextMenuItem, ContextMenuSeparator, Icon, IconButton, Input, ScrollArea, Textarea } from '@/ui'
import { type Line, type ParsedHunk, parseHunks, type Row, rowsOf } from '../diff'
import { type Token, useTokens } from '../useTokens'
import { Counts, StatusLetter } from './marks'

export interface DiffListProps {
  session: string
  files: readonly FileDiff[]
  split: boolean
  folded: Record<string, boolean>
  onFold(path: string, folded: boolean): void
  /** `of commit a1b2c3d`, when the lines are not the files as they are now. */
  place?: string
  /** Scroll to this file. A new object asks again. */
  show?: { path: string }
  finding: boolean
  onCloseFind(): void
  /** What a discarded change goes back to, such as `at the last commit`. Absent: nothing can be discarded here. */
  back?: string
}

interface Picked {
  path: string
  from: number
  to: number
}

const hunkCache = new WeakMap<FileDiff, ParsedHunk[]>()
const hunksOf = (diff: FileDiff) => hunkCache.get(diff) ?? hunkCache.set(diff, parseHunks(diff.hunks)).get(diff)!

/** Every file's changes, one after another. Only what is near the screen is in the page. */
export function DiffList({ session, files, split, folded, onFold, place, show, finding, onCloseFind, back }: DiffListProps) {
  // A comment half written stays, with its lines, while the view is elsewhere.
  const written = useWriting((s) => s[session])
  const [picked, setPicked] = useState<Picked | undefined>(written)
  const writing = !!written
  const write = (lines: Picked) => setWriting(session, { ...lines, text: '' })
  const [needle, setNeedle] = useState('')
  const [match, setMatch] = useState(0)
  const scroller = useRef<HTMLDivElement>(null)
  const dragging = useRef(false)

  // A find opens folded files.
  const shown = finding && needle ? NO_FOLDS : folded
  const lines = useMemo(() => new Map(files.map((diff) => [diff.file.path, hunksOf(diff).flatMap((h) => h.lines)])), [files])
  const box = writing && picked ? { path: picked.path, after: Math.max(picked.from, picked.to) } : undefined
  const rows = useMemo(() => rowsOf(files, hunksOf, { split, folded: shown, box: box && { path: box.path, after: box.after } }), [files, split, shown, box?.path, box?.after]) // eslint-disable-line react-hooks/exhaustive-deps

  // eslint-disable-next-line react-hooks/incompatible-library
  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    getItemKey: (i) => rows[i]!.key,
    estimateSize: (i) => (rows[i]!.kind === 'file' ? 41 : rows[i]!.kind === 'box' ? 132 : 20),
    overscan: 30,
    paddingEnd: 8,
  })

  const found = useMemo(() => {
    const wanted = needle.toLowerCase()
    if (!finding || !wanted) return []
    const has = (line?: Line) => !!line?.text.toLowerCase().includes(wanted)
    return rows.flatMap((row, i) => ((row.kind === 'line' && has(row.line)) || (row.kind === 'pair' && (has(row.left) || has(row.right))) ? [i] : []))
  }, [rows, needle, finding])
  const current = found.length ? found[((match % found.length) + found.length) % found.length] : undefined
  useEffect(() => {
    if (current !== undefined) virtual.scrollToIndex(current, { align: 'center' })
  }, [current, virtual])

  const rowsNow = useRef(rows)
  rowsNow.current = rows
  // It opens where the person was. The diffs come a moment after the view.
  const returned = useRef(false)
  useEffect(() => {
    if (returned.current || !rows.length) return
    returned.current = true
    const was = placeOf(session).changes
    const index = was && !show ? rows.findIndex((row) => row.key === was.key) : -1
    if (index < 0) return
    virtual.scrollToIndex(index, { align: 'start' })
    const timer = setTimeout(() => virtual.scrollToOffset((virtual.getOffsetForIndex(index, 'start')?.[0] ?? 0) + was!.offset), 80)
    return () => clearTimeout(timer)
  }, [rows, show, session, virtual])
  const scrolled = () => {
    const now = virtual.scrollOffset ?? 0
    const row = now > 0 ? virtual.getVirtualItemForOffset(now) : undefined
    keepPlace(session, { changes: row && { key: String(row.key), offset: Math.round(now - row.start) } })
  }
  useEffect(() => {
    if (!show) return
    const at = rowsNow.current.findIndex((row) => row.kind === 'file' && row.diff.file.path === show.path)
    if (at >= 0) virtual.scrollToIndex(at, { align: 'start' })
  }, [show, virtual, files.length])

  useEffect(() => {
    const up = () => (dragging.current = false)
    window.addEventListener('pointerup', up)
    return () => {
      window.removeEventListener('pointerup', up)
      setCommenting(session, false)
    }
  }, [session])
  useEffect(() => void setCommenting(session, writing), [session, writing])

  const closeFind = () => {
    setNeedle('')
    onCloseFind()
  }

  const chosen = picked ? (lines.get(picked.path) ?? []).slice(Math.min(picked.from, picked.to), Math.max(picked.from, picked.to) + 1) : []
  const pick = (path: string, at: number, extend: boolean) => {
    const next = extend && picked?.path === path ? { ...picked, to: at } : { path, from: at, to: at }
    setPicked(next)
    // Words that are written already go with the newly picked lines only when they were asked to.
    if (written) setWriting(session, written.text.trim() ? (extend ? { ...written, ...next } : written) : undefined)
  }
  const press = (path: string, at: number, e: PointerEvent) => {
    if (e.button !== 0) return
    // The box with words in it stays on its own lines.
    if (written?.text.trim() && !e.shiftKey) return
    e.preventDefault()
    scroller.current?.focus({ preventScroll: true })
    dragging.current = true
    pick(path, at, e.shiftKey)
  }
  const comment = (path: string, at: number, extend: boolean) => {
    const lines = extend && picked?.path === path ? { ...picked, to: at } : { path, from: at, to: at }
    if (written?.text.trim() && !extend) return
    setPicked(lines)
    setWriting(session, { ...lines, text: written?.text ?? '' })
  }
  const enter = (path: string, at: number) => {
    if (dragging.current) setPicked((was) => (was?.path === path ? { ...was, to: at } : was))
  }
  const release = () => {
    if (dragging.current && picked && !written) write(picked)
    dragging.current = false
  }
  const close = () => {
    setWriting(session, undefined)
    setPicked(undefined)
    scroller.current?.focus({ preventScroll: true })
  }

  /** Up and Down walk the lines, Shift picks more, Enter writes a comment. */
  const keys = (e: KeyboardEvent) => {
    if (e.target !== scroller.current) return
    if (e.key === 'Escape' && picked) close()
    else if (e.key === 'Enter' && picked) write(picked)
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const step = e.key === 'ArrowDown' ? 1 : -1
      const linesAt = rows.flatMap((row, i) => (row.kind === 'line' ? [{ i, path: row.path, at: row.line.at }] : row.kind === 'pair' ? [{ i, path: row.path, at: (row.right ?? row.left)!.at }] : []))
      const now = picked ? linesAt.findIndex((l) => l.path === picked.path && l.at === picked.to) : -1
      const first = virtual.getVirtualItems().find((item) => item.start >= (scroller.current?.scrollTop ?? 0))?.index ?? 0
      const next = now < 0 ? linesAt.find((l) => l.i >= first) : linesAt[now + step]
      if (!next) return
      pick(next.path, next.at, e.shiftKey)
      virtual.scrollToIndex(next.i)
    } else return
    e.preventDefault()
  }

  const inPick = (path: string, line?: Line) => !!line && picked?.path === path && line.at >= Math.min(picked.from, picked.to) && line.at <= Math.max(picked.from, picked.to)

  return (
    <div className="relative min-h-0 min-w-0 flex-1">
      {finding && (
        <div className="absolute top-1 right-3 z-20 flex items-center gap-1 rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu">
          <Input
            autoFocus
            aria-label="Find in changes"
            onFocus={(e) => e.currentTarget.select()}
            placeholder="Find in changes"
            value={needle}
            onChange={(e) => {
              setNeedle(e.target.value)
              setMatch(0)
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') setMatch((n) => n + (e.shiftKey ? -1 : 1))
              else if (e.key === 'Escape') closeFind()
              else return
              e.preventDefault()
              e.stopPropagation()
            }}
            className="h-7 w-44 text-sm"
          />
          <span role="status" className="min-w-16 text-center text-xs text-muted-foreground">
            {!needle ? '' : found.length ? `${(((match % found.length) + found.length) % found.length) + 1} of ${found.length}` : 'No matches'}
          </span>
          <IconButton size="sm" icon={ChevronUp} label="Previous match" onClick={() => setMatch((n) => n - 1)} />
          <IconButton size="sm" icon={ChevronDown} label="Next match" onClick={() => setMatch((n) => n + 1)} />
          <IconButton size="sm" icon={X} label="Close find" onClick={closeFind} />
        </div>
      )}
      {/* The bar lies over the lines: their colours reach the edge. */}
      <ScrollArea
        className="h-full font-mono text-xs leading-5"
        viewport={{ ref: scroller, onScroll: scrolled, tabIndex: 0, role: 'group', 'aria-label': 'Changes by line. Arrow keys pick lines, Enter comments.', onKeyDown: keys, onPointerUp: release, className: '!overflow-x-hidden focus-visible:-outline-offset-2' }}
      >
        <div className="relative" style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map((item) => {
            const row = rows[item.index]!
            const foot = (rows[item.index + 1]?.kind ?? 'file') === 'file'
            return (
              <div key={item.key} data-index={item.index} ref={virtual.measureElement} className={cn('absolute top-0 left-0 w-full px-2', row.kind === 'file' && 'pt-2')} style={{ transform: `translateY(${item.start}px)` }}>
                {/* Each file is a box of its own, made of the rows it has. */}
                <div className={cn('overflow-clip border-x border-border', item.index === current ? 'bg-warning/25' : 'bg-card', row.kind === 'file' && 'rounded-t-control border-t', foot && 'rounded-b-control border-b')}>
                {row.kind === 'file' ? (
                  <FileHead row={row} onFold={onFold} session={session} back={back} />
                ) : row.kind === 'hunk' ? (
                  <HunkHead session={session} diff={files.find((f) => f.file.path === row.path)!} part={Number(row.key.slice(row.key.lastIndexOf(':h') + 2))} text={row.text} back={back} />
                ) : row.kind === 'note' ? (
                  <div className="px-3 py-1.5 font-sans text-sm text-muted-foreground">{row.text}</div>
                ) : row.kind === 'box' ? (
                  <CommentBox
                    label={rangeLabel(chosen)}
                    text={written?.text ?? ''}
                    onText={(text) => written && setWriting(session, { ...written, text })}
                    onCancel={close}
                    onAdd={(text) => {
                      // A bot's message is words only, with no chips: the comment goes into its box as the words it sends.
                      const bot = botAt(session)
                      if (bot === undefined) addComment(session, row.path, chosen, text, place)
                      else addToDraft(botKey(bot), commentText(row.path, chosen, text, place))
                      close()
                    }}
                  />
                ) : (
                  <LineMenu
                    session={session}
                    diff={files.find((f) => f.file.path === row.path)!}
                    part={row.hunk}
                    line={row.kind === 'pair' ? (row.right ?? row.left)! : row.line}
                    back={back}
                    onComment={(at) => {
                      setPicked({ path: row.path, from: at, to: at })
                      write({ path: row.path, from: at, to: at })
                    }}
                  >
                    <div>
                      <DiffRow row={row} hunk={hunksOf(files.find((f) => f.file.path === row.path)!)[row.hunk]!} left={row.kind === 'pair' ? inPick(row.path, row.left) : false} right={row.kind === 'pair' ? inPick(row.path, row.right) : inPick(row.path, row.line)} onPress={press} onEnter={enter} onComment={comment} />
                    </div>
                  </LineMenu>
                )}
                </div>
              </div>
            )
          })}
        </div>
      </ScrollArea>
    </div>
  )
}

const NO_FOLDS: Record<string, boolean> = {}

type Diffed = { session: string; diff: FileDiff; back?: string }

const ask = ({ session, diff, back }: Diffed, part?: number) => openOverlay('discard', { session, diff, part, back: back! })
const show = (session: string, path: string, line?: number) => {
  openFile(session, path, { line })
  openTool(session, 'files')
}
const copy = (text: string, done: string) => void navigator.clipboard.writeText(text).then(() => notify(done), failed("Couldn't copy"))

/** What a file offers, at its header and in the list of files. */
export function FileMenu({ session, diff, back, children }: Diffed & { children: ReactElement }) {
  const why = keeps(diff)
  return (
    <ContextMenu
      content={
        <>
          {diff.file.status !== 'deleted' && <ContextMenuItem onSelect={() => show(session, diff.file.path)}>Open file</ContextMenuItem>}
          <ContextMenuItem onSelect={() => copy(diff.file.path, 'Path copied.')}>Copy path</ContextMenuItem>
          {back && (
            <>
              <ContextMenuSeparator />
              <ContextMenuItem destructive disabled={!!why} hint={why} onSelect={() => ask({ session, diff, back })}>
                {diff.file.status === 'deleted' ? 'Restore file…' : 'Discard changes…'}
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

function FileHead({ row: { diff, folded }, onFold, session, back }: { row: Extract<Row, { kind: 'file' }>; onFold: DiffListProps['onFold']; session: string; back?: string }) {
  const { path, from, status, added, removed } = diff.file
  const name = path.lastIndexOf('/') + 1
  const able = !!back && !keeps(diff)
  return (
    <FileMenu session={session} diff={diff} back={back}>
      <div className={cn('group transition-state relative flex h-8 items-center bg-well font-sans text-sm hover:bg-hover', !folded && 'border-b border-border')}>
        <button type="button" aria-expanded={!folded} onClick={() => onFold(path, !folded)} className="flex h-full min-w-0 flex-1 items-center gap-2 px-2.5 text-left focus-visible:-outline-offset-2">
          <Chevron open={!folded} size={14} className="text-icon" />
          <StatusLetter status={status} />
          <span className="flex min-w-0 flex-1" title={from ? `${from} is now ${path}` : path}>
            <span className="truncate text-muted-foreground">
              {from && (
                <>
                  {from} <Icon icon={ArrowRight} size={12} className="inline align-[-1px] text-icon" />{' '}
                </>
              )}
              {path.slice(0, name)}
            </span>
            <span className="max-w-full shrink-0 truncate font-medium text-foreground">{path.slice(name)}</span>
          </span>
          <span className={cn('flex', able && 'group-hover:opacity-0 group-has-[:focus-visible]:opacity-0')}>
            <Counts added={added} removed={removed} />
          </span>
        </button>
        {able && (
          <IconButton size="sm" icon={Undo2} label={status === 'deleted' ? `Restore ${path}` : `Discard the changes in ${path}`} className="absolute top-1 right-1.5 opacity-0 group-hover:opacity-100 group-has-[:focus-visible]:opacity-100 [@media(hover:none)]:static [@media(hover:none)]:mr-1.5 [@media(hover:none)]:opacity-100" onClick={() => ask({ session, diff, back })} />
        )}
      </div>
    </FileMenu>
  )
}

/** A part of a file's changes, which can be discarded by itself. A deleted or new file is one whole. */
function HunkHead({ session, diff, part, text, back }: Diffed & { part: number; text: string }) {
  return (
    <div className="group flex items-center gap-2 px-2.5 font-sans text-faint" title={text}>
      <span className="min-w-0 flex-1 truncate">{text.replace(/^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@/, 'Line $1')}</span>
      {back && !keeps(diff) && diff.file.status === 'modified' && (
        <button type="button" onClick={() => ask({ session, diff, back }, part)} className="focus-ring shrink-0 rounded-sm font-sans text-xs opacity-0 group-hover:opacity-100 hover:text-destructive focus-visible:opacity-100 [@media(hover:none)]:opacity-100">
          Discard this part
        </button>
      )}
    </div>
  )
}

function LineMenu({ session, diff, part, line, back, onComment, children }: Diffed & { part: number; line: Line; onComment(at: number): void; children: ReactElement }) {
  return (
    <ContextMenu
      content={
        <>
          <ContextMenuItem movesFocus onSelect={() => onComment(line.at)}>
            Comment on this line
          </ContextMenuItem>
          <ContextMenuItem onSelect={() => copy(window.getSelection()?.toString() || line.text, 'Copied.')}>Copy</ContextMenuItem>
          {line.new !== undefined && <ContextMenuItem onSelect={() => show(session, diff.file.path, line.new)}>Open file here</ContextMenuItem>}
          {back && !keeps(diff) && diff.file.status === 'modified' && (
            <>
              <ContextMenuSeparator />
              <ContextMenuItem destructive onSelect={() => ask({ session, diff, back }, part)}>
                Discard this part…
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

interface DiffRowProps {
  row: Extract<Row, { kind: 'line' | 'pair' }>
  hunk: ParsedHunk
  left: boolean
  right: boolean
  onPress(path: string, at: number, e: PointerEvent): void
  onEnter(path: string, at: number): void
  onComment(path: string, at: number, extend: boolean): void
}

const DiffRow = memo(
  function DiffRow({ row, hunk, left, right, onPress, onEnter, onComment }: DiffRowProps) {
    const tokens = useTokens(hunk, languageOf(row.path))

    const half = (line: Line | undefined, numbers: (number | undefined)[], on: boolean) => (
      <div
        className={cn('group/line relative flex min-w-0 flex-1 cursor-pointer items-stretch', !line ? 'bg-muted/40' : on ? 'bg-info/20' : TONE[line.sign])}
        onPointerEnter={line && (() => onEnter(row.path, line.at))}
        // A click on the line starts a comment. A drag across its words selects them, as anywhere.
        onClick={line && ((e) => window.getSelection()?.isCollapsed !== false && !(e.target as Element).closest('[data-gutter]') && onComment(row.path, line.at, e.shiftKey))}
      >
        {line && (
          <>
            <span aria-hidden data-gutter onPointerDown={(e) => onPress(row.path, line.at, e)} className="flex shrink-0 cursor-pointer text-right text-faint select-none hover:text-foreground" title="Click or drag to comment on lines">
              {numbers.map((n, i) => (
                <span key={i} className="w-9 pr-2">
                  {n ?? ''}
                </span>
              ))}
            </span>
            <span className={cn('w-3 shrink-0 select-none', line.sign === '+' ? 'text-success' : 'text-destructive')}>{line.sign === '-' ? '−' : line.sign}</span>
            <span className="selectable min-w-0 flex-1 pr-3 [overflow-wrap:anywhere] whitespace-pre-wrap text-foreground">
              <Coloured tokens={tokens(line)} text={line.text} />
              {line.noBreak && <span className="ml-2 text-faint">no newline at end</span>}
            </span>
            <span aria-hidden className="pointer-events-none absolute top-0 right-1 hidden items-center gap-1 rounded-sm bg-lid px-1.5 font-sans text-muted-foreground shadow-pop ring-1 ring-ring-menu select-none group-hover/line:flex">
              <Icon icon={MessageSquarePlus} size={12} />
              Comment
            </span>
          </>
        )}
      </div>
    )
    if (row.kind === 'line') return <div className="flex">{half(row.line, [row.line.old, row.line.new], right)}</div>
    return (
      <div className="flex">
        {half(row.left, [row.left?.old], left)}
        <span className="w-px shrink-0 bg-border" />
        {half(row.right, [row.right?.new], right)}
      </div>
    )
  },
  (a, b) => a.row.key === b.row.key && a.row.kind === b.row.kind && a.hunk === b.hunk && a.left === b.left && a.right === b.right && a.onEnter === b.onEnter && a.onComment === b.onComment,
)

const TONE = { '+': 'bg-success/12', '-': 'bg-destructive/10', ' ': '' }

function Coloured({ tokens, text }: { tokens: Token[] | undefined; text: string }) {
  if (!tokens) return text || ' '
  return tokens.length ? (
    tokens.map((token, i) => (
      <span key={i} style={{ color: token.color }}>
        {token.content}
      </span>
    ))
  ) : (
    ' '
  )
}

function CommentBox({ label, text, onText, onAdd, onCancel }: { label: string; text: string; onText(text: string): void; onAdd(text: string): void; onCancel(): void }) {
  return (
    <div className="flex flex-col gap-2 border-y border-border p-2 font-sans">
      <Textarea
        autoFocus
        aria-label={`Comment on ${label}`}
        placeholder={`Comment on ${label}`}
        value={text}
        onChange={(e) => onText(e.target.value)}
        onKeyDown={(e) => {
          // Words stay: the press leaves the field.
          if (e.key === 'Escape') text.trim() ? e.currentTarget.blur() : onCancel()
          else if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) onAdd(text)
          else return
          e.preventDefault()
          e.stopPropagation()
        }}
        className="min-h-14 text-sm"
      />
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 text-xs text-faint">Added to your next message</span>
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" variant="primary" disabled={!text.trim()} onClick={() => onAdd(text)}>
          Add comment
        </Button>
      </div>
    </div>
  )
}
