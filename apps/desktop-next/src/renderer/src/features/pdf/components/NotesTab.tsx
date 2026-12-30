import { type KeyboardEvent, useMemo, useRef, useState } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { Copy, Download, EllipsisVertical, FileDown, NotebookPen, Plus } from 'lucide-react'
import type { Hue } from '@shared/pdfNotes'
import { useStore } from 'zustand'
import { cn } from '@/lib/cn'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { EmptyState, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, SearchField } from '@/ui'
import type { Notebook } from '../notebook'
import { saveCopy } from '../saveCopy'
import { shortTitle } from '../read/citation'
import { pageName } from '../read/labels'
import { grouped, inPageOrder, kept, lineOf, markdown } from '../read/notesList'
import { FILL, Hues } from './hues'

/** Every note and highlight of the file, by chapter. */
export function NotesTab({ notebook, path, onGo, onNew }: { notebook: Notebook; path: string; onGo(): void; onNew(): void }) {
  const { notes, lost, selected, places, saved } = useStore(notebook.store)
  const { outline, labels, info } = useStore(notebook.book.store)
  const [words, setWords] = useState('')
  const [hues, setHues] = useState<readonly Hue[]>([])
  const groups = useMemo(() => {
    // A passage that moved is listed where it is now.
    const now = notes.map((note) => (note.kind.kind === 'passage' && places.has(note.id) ? { ...note, kind: { ...note.kind, at: notebook.placeOf(note)! } } : note))
    return grouped(inPageOrder(now).filter((note) => kept(note, { words, hues })), outline)
  }, [notes, places, outline, words, hues, notebook])
  const rows = useMemo(() => groups.flatMap(({ title, notes }) => [{ title, count: notes.length } as const, ...notes.map((note) => ({ note }) as const)]), [groups])
  const [position, setAt] = useState(1)
  // A filter can leave the previous position on a heading or beyond the end.
  const at = rows[position] && 'note' in rows[position] ? position : rows.findIndex((row) => 'note' in row)
  const scroll = useRef<HTMLDivElement>(null)
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtual = useVirtualizer({ count: rows.length, getScrollElement: () => scroll.current, estimateSize: (n) => ('note' in rows[n]! ? 32 : 30), overscan: 12 })
  const text = () => markdown(groups, { info, path, labels })
  const go = (n: number) => {
    const row = rows[n]
    if (!row || !('note' in row)) return
    setAt(n)
    const note = notes.find(({ id }) => id === row.note.id)!
    notebook.goTo(note)
    if (note.kind.kind !== 'desk') onGo()
  }
  const step = (by: 1 | -1) => {
    let n = at
    do n += by
    while (rows[n] && !('note' in rows[n]!))
    if (!rows[n]) return
    setAt(n)
    virtual.scrollToIndex(n)
  }
  const keys = (event: KeyboardEvent) => {
    if (event.key === 'ArrowDown') step(1)
    else if (event.key === 'ArrowUp') step(-1)
    else if (event.key === 'Enter' || event.key === ' ') go(at)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  const here = rows[at]

  if (!notes.length) return <EmptyState className="h-full" icon={NotebookPen} title="No notes yet" description="Select words to highlight them or to add a note." />
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-1 p-2 pb-1">
        <SearchField
          className="min-w-0 flex-1"
          aria-label="Search notes"
          placeholder="Search"
          value={words}
          onChange={(e) => setWords(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') scroll.current?.focus()
            else if (e.key === 'Escape' && words) setWords('')
            else return
            e.preventDefault()
            e.stopPropagation()
          }}
        />
        <IconButton icon={Plus} label="New unpinned note" onClick={onNew} />
        <Menu>
          <MenuTrigger asChild>
            <IconButton icon={EllipsisVertical} label="Export notes" />
          </MenuTrigger>
          <MenuContent align="end">
            <MenuItem icon={Copy} onSelect={() => void navigator.clipboard.writeText(text()).then(() => notify('Copied'), failed("Couldn't copy"))}>
              Copy as Markdown
            </MenuItem>
            <MenuItem icon={Download} onSelect={() => void call('app.saveText', { name: `${shortTitle(info, path)} notes.md`, text: text() }).catch(failed("Couldn't save the file"))}>
              Export as Markdown…
            </MenuItem>
            <MenuItem icon={FileDown} onSelect={() => void saveCopy(notebook, path).catch(failed("Couldn't save the copy"))}>
              Save PDF with notes…
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
      <div className="px-2 pb-1">
        <Hues value={hues} label="Show only" onPick={(hue) => setHues(hues.includes(hue) ? hues.filter((one) => one !== hue) : [...hues, hue])} />
      </div>
      {!saved && <p className="px-4 pb-1 text-xs text-warning">These notes aren't saved. You lose them when Nexus closes.</p>}
      <div ref={scroll} role="listbox" aria-label="Notes" tabIndex={0} aria-activedescendant={here && 'note' in here ? `pdf-note-${here.note.id}` : undefined} onKeyDown={keys} className="group/notes min-h-0 flex-1 overflow-auto px-2 pb-2 outline-none">
        {!rows.length && <p className="px-2 py-1 text-xs text-muted-foreground">No results</p>}
        <div className="relative" style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map(({ index, start }) => {
            const row = rows[index]!
            if (!('note' in row))
              return (
                <p key={`${row.title}${index}`} className="absolute inset-x-0 flex h-7.5 items-end gap-2 px-2 pb-1 text-xs font-medium text-muted-foreground" style={{ top: start }}>
                  <span className="fade-end min-w-0 flex-1">{row.title}</span>
                  <span className="text-faint tabular-nums">{row.count}</span>
                </p>
              )
            const { note } = row
            const { text, quoted } = lineOf(note)
            const page = notebook.placeOf(notes.find(({ id }) => id === note.id) ?? note)?.page
            const gone = lost.has(note.id)
            return (
              <div
                key={note.id}
                id={`pdf-note-${note.id}`}
                role="option"
                aria-selected={note.id === selected}
                title={gone ? 'This text is no longer in the file' : text}
                onClick={() => go(index)}
                className={cn('transition-state absolute inset-x-0 flex h-8 cursor-default items-center gap-2 rounded-sm px-2 text-sm text-secondary hover:bg-hover', note.id === selected && 'bg-selected text-foreground', index === at && 'group-focus-visible/notes:ring-1 group-focus-visible/notes:ring-focus')}
                style={{ top: start }}
              >
                <span aria-hidden className={cn('size-2.5 shrink-0 rounded-full', FILL[note.hue])} />
                <span className={cn('fade-end min-w-0 flex-1', quoted && 'text-muted-foreground')}>{quoted ? `“${text}”` : text}</span>
                <span className="shrink-0 text-xs text-faint tabular-nums">{gone ? 'Not found' : page && pageName(labels, page)}</span>
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
