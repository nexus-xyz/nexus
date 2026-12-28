import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { ChevronRight } from 'lucide-react'
import { useStore } from 'zustand'
import { cn } from '@/lib/cn'
import { Icon, SearchField } from '@/ui'
import type { Book } from '../book'
import { pageName } from '../read/labels'
import { outlineRows, rowOf, sectionAt } from '../read/outline'

const ROW = 28

/** The file's own contents: where the person is in it, folded as they left it, with a filter. */
export function Contents({ book, onGo }: { book: Book; onGo(): void }) {
  const { outline, spot, labels } = useStore(book.store)
  const [open, setOpen] = useState<ReadonlyMap<number, boolean>>(new Map())
  const [words, setWords] = useState('')
  const rows = useMemo(() => outlineRows(outline, open, words), [outline, open, words])
  const here = useMemo(() => sectionAt(outline, spot), [outline, spot])
  const current = here < 0 ? -1 : rowOf(outline, rows, here)
  const [picked, setPicked] = useState<number>()
  const at = Math.min(Math.max(picked === undefined ? current : rows.findIndex(({ entry }) => entry === picked), 0), rows.length - 1)
  const scroll = useRef<HTMLDivElement>(null)
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtual = useVirtualizer({ count: rows.length, getScrollElement: () => scroll.current, estimateSize: () => ROW, overscan: 12 })
  // It follows the reader, one row above or below what is in sight at a time.
  useEffect(() => {
    if (current >= 0) virtual.scrollToIndex(current)
  }, [current, virtual])

  const go = (row: number) => {
    const entry = outline[rows[row]?.entry ?? -1]
    if (!entry?.to) return
    setPicked(rows[row]!.entry)
    book.jump(entry.to)
    onGo()
  }
  const fold = (row: number, to: boolean) => setOpen(new Map(open).set(rows[row]!.entry, to))
  const step = (to: number) => {
    const row = Math.min(Math.max(to, 0), rows.length - 1)
    setPicked(rows[row]?.entry)
    virtual.scrollToIndex(row)
  }
  const keys = (event: KeyboardEvent) => {
    const row = rows[at]
    if (!row) return
    if (event.key === 'ArrowDown') step(at + 1)
    else if (event.key === 'ArrowUp') step(at - 1)
    else if (event.key === 'Home') step(0)
    else if (event.key === 'End') step(rows.length - 1)
    else if (event.key === 'Enter' || event.key === ' ') go(at)
    else if (event.key === 'ArrowRight' && row.open === false && !words) fold(at, true)
    else if (event.key === 'ArrowRight' && row.open) step(at + 1)
    else if (event.key === 'ArrowLeft' && row.open && !words) fold(at, false)
    else if (event.key === 'ArrowLeft') step(rows.findLastIndex((one, n) => n < at && outline[one.entry]!.depth < outline[row.entry]!.depth))
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="p-2">
        <SearchField
          aria-label="Search the table of contents"
          placeholder="Search"
          value={words}
          onChange={(e) => setWords(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') scroll.current?.focus()
            else if (e.key === 'Enter') go(rows.findIndex(({ hit }) => hit))
            else if (e.key === 'Escape' && words) setWords('')
            else return
            e.preventDefault()
            e.stopPropagation()
          }}
        />
      </div>
      <div ref={scroll} role="tree" aria-label="Table of contents" tabIndex={0} aria-activedescendant={rows[at] && `pdf-section-${rows[at].entry}`} onKeyDown={keys} className="group/tree min-h-0 flex-1 overflow-auto px-2 pb-2 outline-none">
        {!rows.length && <p className="px-2 py-1 text-xs text-muted-foreground">No matching sections.</p>}
        <div className="relative" style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map(({ index, start }) => {
            const row = rows[index]!
            const entry = outline[row.entry]!
            return (
              <div
                key={row.entry}
                id={`pdf-section-${row.entry}`}
                role="treeitem"
                aria-level={entry.depth + 1}
                aria-expanded={row.open}
                aria-selected={index === current}
                aria-disabled={!entry.to || undefined}
                title={entry.title}
                onClick={() => (entry.to ? go(index) : row.open !== undefined && fold(index, !row.open))}
                className={cn(
                  'transition-state absolute inset-x-0 flex h-7 cursor-default items-center gap-1 rounded-sm pr-2 text-sm text-secondary hover:bg-hover',
                  index === current && 'bg-selected text-foreground',
                  index === at && 'group-focus-visible/tree:ring-1 group-focus-visible/tree:ring-focus',
                )}
                style={{ top: start, paddingLeft: 4 + entry.depth * 12 }}
              >
                <span
                  aria-hidden
                  className="flex size-4 shrink-0 items-center justify-center text-icon"
                  onClick={(e) => {
                    if (row.open === undefined || words) return
                    e.stopPropagation()
                    fold(index, !row.open)
                  }}
                >
                  {row.open !== undefined && <Icon icon={ChevronRight} size={14} className={row.open ? 'rotate-90' : undefined} />}
                </span>
                <span className="fade-end min-w-0 flex-1">
                  {row.hit ? (
                    <>
                      {entry.title.slice(0, row.hit[0])}
                      <mark>{entry.title.slice(...row.hit)}</mark>
                      {entry.title.slice(row.hit[1])}
                    </>
                  ) : (
                    entry.title
                  )}
                </span>
                {entry.to && <span className="shrink-0 text-xs text-faint tabular-nums">{pageName(labels, entry.to.page)}</span>}
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
