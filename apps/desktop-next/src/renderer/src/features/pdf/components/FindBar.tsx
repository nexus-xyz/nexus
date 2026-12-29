import { useEffect, useRef, useState } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { ChevronDown, ChevronUp, List, X } from 'lucide-react'
import { useStore } from 'zustand'
import { cn } from '@/lib/cn'
import { keyCaps } from '@/models/keys'
import { IconButton, Input } from '@/ui'
import type { Book } from '../book'
import type { Matches } from '../read/find'
import { pageName } from '../read/labels'

const ROW = 28

/** Find, over the top right of the pages. It takes the whole width of a narrow pane, and its list never more than a third of the height. */
export function FindBar({ book, onClose }: { book: Book; onClose(): void }) {
  const { typed, matches, noText, scanning } = useStore(book.store)
  const [words, setWords] = useState(book.typing ?? typed)
  const [list, setList] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  // A pause in the typing, not each letter: a book of a thousand pages is searched again for each.
  useEffect(() => {
    if (words === book.state.typed) return
    const timer = setTimeout(() => book.find(words), 150)
    return () => clearTimeout(timer)
  }, [words, book])
  useEffect(() => {
    if (!book.asksCursor) return
    // In the middle of a word, the next letter goes on with it.
    if (book.typing === undefined) field.current?.select()
    else field.current?.setSelectionRange(book.typing.length, book.typing.length)
  }, [book])
  const step = (by: 1 | -1) => {
    if (words !== book.state.typed) book.find(words)
    else book.step(by)
  }
  const none = noText || !matches?.hits.length
  return (
    <div data-pdf-find className="absolute top-2 right-3 left-3 z-20 ml-auto flex max-w-96 flex-col rounded-md bg-lid shadow-pop ring-1 ring-ring-menu">
      <div className="flex items-center gap-1 p-1">
        <Input
          ref={field}
          autoFocus={book.asksCursor}
          type="search"
          aria-label="Find in this PDF"
          placeholder="Find in this PDF"
          value={words}
          onChange={(e) => {
            book.type(e.target.value)
            setWords(e.target.value)
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') step(e.shiftKey ? -1 : 1)
            else if (e.key === 'ArrowDown' && !none) setList(true)
            else return
            e.preventDefault()
          }}
          className="h-7 min-w-0 flex-1 text-sm"
        />
        <span role="status" className="shrink-0 px-1 text-center text-xs text-muted-foreground tabular-nums">
          {book.countWords}
        </span>
        {!noText && (
          <>
            <IconButton size="sm" icon={List} label={list ? 'Hide matches' : 'Show matches'} active={list} aria-expanded={list} disabled={none} onClick={() => setList(!list)} />
            <IconButton size="sm" icon={ChevronUp} label="Previous match" shortcut={keyCaps('Mod+Shift+G')} disabled={none} onClick={() => step(-1)} />
            <IconButton size="sm" icon={ChevronDown} label="Next match" shortcut={keyCaps('Mod+G')} disabled={none} onClick={() => step(1)} />
          </>
        )}
        <IconButton size="sm" icon={X} label="Close find" shortcut={keyCaps('Escape')} onClick={onClose} />
      </div>
      {scanning && <span role="status" className="px-2 pb-2 text-xs text-muted-foreground tabular-nums">Reading the scanned pages… {scanning.done} of {scanning.total}</span>}
      {list && matches && !none && <Results book={book} matches={matches} />}
    </div>
  )
}

/** Two to eight whole rows, in no more than a third of the view. */
const listHeight = (view: number, hits: number) => Math.min(Math.max(Math.floor(view / 3 / ROW), 2), 8, Math.max(hits, 1)) * ROW

function Results({ book, matches: { hits, current } }: { book: Book; matches: Matches }) {
  const { labels } = useStore(book.store)
  const scroll = useRef<HTMLDivElement>(null)
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtual = useVirtualizer({ count: hits.length, getScrollElement: () => scroll.current, estimateSize: () => ROW, overscan: 6 })
  useEffect(() => {
    if (current >= 0) virtual.scrollToIndex(current)
  }, [current, virtual])
  return (
    <div className="border-t border-border p-1">
      <div
        ref={scroll}
        role="listbox"
        aria-label="Matches"
        tabIndex={0}
        aria-activedescendant={current >= 0 ? `pdf-match-${current}` : undefined}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
          e.preventDefault()
          e.stopPropagation()
          book.step(e.key === 'ArrowDown' ? 1 : -1)
        }}
        className="overflow-auto outline-none focus-visible:ring-1 focus-visible:ring-focus"
        style={{ height: listHeight(book.host.clientHeight, hits.length) }}
      >
        <div className="relative" style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map(({ index, start }) => {
            const { page, before, found, after } = hits[index]!
            return (
              <div key={index} id={`pdf-match-${index}`} role="option" aria-selected={index === current} onClick={() => book.pick(index)} className={cn('transition-state absolute inset-x-0 flex h-7 cursor-default items-center gap-3 rounded-sm px-2 text-xs text-muted-foreground hover:bg-hover', index === current && 'bg-selected')} style={{ top: start }}>
                {/* The words before are cut at their start: the match itself is always in sight. */}
                <span className="flex min-w-0 flex-1 whitespace-pre">
                  <span className="min-w-0 truncate [direction:rtl]">
                    <bdi>{before.trimEnd()}</bdi>
                  </span>
                  {/* The spaces round it are here: at the end of a cut line they would go. */}
                  <span className="shrink-0 font-medium text-foreground">{`${/\s$/.test(before) ? ' ' : ''}${found}${/^\s/.test(after) ? ' ' : ''}`}</span>
                  <span className="fade-end min-w-0 flex-1">{after.trimStart()}</span>
                </span>
                <span className="shrink-0 text-faint tabular-nums">{pageName(labels, page + 1)}</span>
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
