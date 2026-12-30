import { type KeyboardEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { MessageSquarePlus } from 'lucide-react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { keepFilePlace, placeOf } from '@/models/places'
import { takeFocus } from '@/models/workbench/files'
import { Button, EmptyState, IconButton } from '@/ui'
import { askAbout } from '../ask'
import { openNotebook } from '../read'
import { keepRows, openAt, rowsLeft } from '../layout'
import type { Notebook as Book } from '../notebook'
import { Cell } from './Cell'
import { FindBar } from './FindBar'
import '../prose.css'

export interface Props {
  session: string
  path: string
  forAgent: string
  onAsk(words: string): void
  text: string
  cut: boolean
  /** Changes with the file. Absent for text that is not saved: nothing is measured for it. */
  version?: string
  showSource(): void
  image(href: string): { path: string; type: string } | undefined
}

export function Notebook(props: Props) {
  const { text, cut, showSource } = props
  const opened = useMemo(() => (cut ? undefined : openNotebook(text)), [cut, text])
  // The list needs its width before it draws: the heights it kept hold for one width.
  const [pane, setPane] = useState<HTMLDivElement | null>(null)
  if (opened?.kind === 'notebook' && opened.notebook.cells.length) {
    return <div ref={setPane} className="h-full">{pane && <Cells {...props} pane={pane} book={opened.notebook} />}</div>
  }
  let title = "Couldn't read this notebook"
  let description = "This file isn't a valid Jupyter notebook."
  if (!opened) description = 'This notebook exceeds the 64 MB preview limit.'
  else if (opened.kind === 'old-format') description = 'This notebook uses format ' + opened.version + '. Save it in format 4 with Jupyter to preview it here.'
  else if (opened.kind === 'notebook') {
    title = 'This notebook is empty'
    description = 'There are no cells to show.'
  } else if (opened.why === 'not-json') description = "This file doesn't contain valid JSON."
  return <EmptyState className="h-full" title={title} description={description} action={<Button onClick={showSource}>Show source</Button>} />
}

const ESTIMATE = 132

function Cells({ book: { cells, language }, pane, session, path, version, image, forAgent, onAsk }: Props & { book: Book; pane: HTMLElement }) {
  const scroller = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    // A slow file can arrive after the person has already moved back to the chat.
    const active = document.activeElement
    if (active === document.body || active?.closest('[role=tree], [data-files-pane], [data-file-view]')) {
      scroller.current?.focus({ preventScroll: true })
    }
  }, [])
  useEffect(() => takeFocus(path, scroller), [path])
  // Source and preview have different scroll positions. Store the cell and offset separately because heights vary.
  const row = path + '\0cell'
  const offset = path + '\0offset'
  const id = session + '\0' + path
  const [initial] = useState(() => {
    const kept = placeOf(session).files
    const index = Math.min(kept?.[row] ?? 0, cells.length - 1)
    const into = kept?.[offset] ?? 0
    const width = pane.clientWidth
    const rows = rowsLeft(id, version, width)
    return { index, key: cells[index]!.key, offset: into, version, width, rows, top: openAt(cells, rows ?? [], index, into, ESTIMATE) }
  })
  const anchor = useRef<{ index: number; key: string; offset: number }>(initial)
  const key = useCallback((index: number) => cells[index]!.key, [cells])
  // eslint-disable-next-line react-hooks/incompatible-library
  const list = useVirtualizer({
    count: cells.length,
    getScrollElement: () => scroller.current,
    getItemKey: key,
    estimateSize: () => ESTIMATE,
    overscan: 3,
    initialMeasurementsCache: initial.rows,
    initialOffset: initial.top,
  })
  // Heights hold for one width and one version of the file. Rows that are not mounted keep theirs when either changes,
  // so nothing of such a visit is kept.
  const changed = useRef(false)
  useEffect(() => {
    const observer = new ResizeObserver(() => {
      // Zero is a view that is going away, not one that is narrower.
      if (pane.clientWidth && pane.clientWidth !== initial.width) changed.current = true
    })
    observer.observe(pane)
    return () => observer.disconnect()
  }, [initial, pane])
  useEffect(() => {
    if (version !== initial.version) changed.current = true
  }, [version, initial])
  useEffect(() => () => {
    // A row of a hidden view was measured as zero.
    const rows = list.takeSnapshot().filter((row) => row.size)
    keepRows(id, initial.version && !changed.current ? { version: initial.version, width: initial.width, rows } : undefined)
  }, [id, initial, list])
  useLayoutEffect(() => {
    // A file watch can insert cells above the one that was being read.
    const was = anchor.current
    const index = cells.findIndex((cell) => cell.key === was.key)
    if (index < 0 || (!index && !was.offset)) return
    // Wait for the overscan rows to replace their estimates with measured heights.
    const frame = requestAnimationFrame(() => {
      const start = list.getOffsetForIndex(index, 'start')
      if (start) list.scrollToOffset(start[0] + was.offset)
    })
    return () => cancelAnimationFrame(frame)
  }, [cells, list])
  const jump = useCallback((index: number) => list.scrollToIndex(index, { align: 'center' }), [list])
  // Native scrolling stops at the estimated edge. The virtualizer follows the last rows as they are measured.
  function move(event: KeyboardEvent<HTMLDivElement>) {
    if (event.target !== event.currentTarget || event.shiftKey || event.altKey || event.defaultPrevented) return
    if (event.key === 'End') list.scrollToEnd()
    else if (event.key === 'Home') list.scrollToOffset(0)
    else return
    event.preventDefault()
  }
  function remember() {
    const top = scroller.current?.scrollTop ?? 0
    const item = list.getVirtualItemForOffset(top)
    if (!item) return
    anchor.current = { index: item.index, key: String(item.key), offset: top - item.start }
    keepFilePlace(session, row, item.index)
    keepFilePlace(session, offset, top - item.start)
  }
  return (
    <FindBar cells={cells} scroll={scroller} jump={jump}>
      <div tabIndex={0} data-notebook-code className="scroll-y h-full overflow-y-auto outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-focus" ref={scroller} onScroll={remember} onKeyDown={move} role="list" aria-label="Notebook cells">
        <div className="relative mx-auto max-w-4xl" style={{ height: list.getTotalSize() }}>
          {list.getVirtualItems().map((item) => (
            <div key={item.key} ref={list.measureElement} data-index={item.index} role="listitem" aria-posinset={item.index + 1} aria-setsize={cells.length}
              className="group/cell absolute inset-x-0 top-0 py-3 pr-9 pl-12"
              style={{ transform: 'translateY(' + item.start + 'px)' }}>
              <IconButton
                icon={MessageSquarePlus}
                size="sm"
                label="Ask about this cell"
                className="absolute right-2 opacity-0 group-hover/cell:opacity-100 focus-visible:opacity-100 pointer-coarse:opacity-100"
                onClick={() => onAsk(askAbout(cells[item.index]!, forAgent))}
              />
              <Cell cell={cells[item.index]!} language={language} session={session} image={image} />
            </div>
          ))}
        </div>
      </div>
    </FindBar>
  )
}
