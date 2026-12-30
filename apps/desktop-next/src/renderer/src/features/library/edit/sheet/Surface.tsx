import { ChevronDown } from 'lucide-react'
import { type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { cn } from '@/lib/cn'
import { Icon, Menu, MenuCheckItem, MenuContent, MenuTrigger } from '@/ui'
import { alignsRight, columnName, formatCellValue, inkOn, inputOf, isError, SHEET_LIMITS, type SheetTab } from '@shared/nexus-kit/sheet'
import type { Peer } from './doc'
import type { Axis } from './edits'
import type { Grid } from './grid'
import { addressOf, cellAt, isFilled, optionsAt, type Point, usedOf, widthOf, within } from './places'

// A sheet under the hand: only the cells in view are there. The names of the rows and columns, and those that stay in
// view, are in strips that the browser itself holds in place. What a press does is in grid.ts.

const ROW = 28
const HEAD = { w: 44, h: 26 }
/** Empty rows and columns after the last one, to go on in. */
const ROOM = { row: 60, column: 6 }
const LEAST = { row: 40, column: 20 }
/** Rows and columns that are drawn before they come into view. */
const AHEAD = { row: 6, column: 1 }
/** About how wide a letter is. */
const LETTER = 7.5
/** Two presses of a finger on one cell this soon write into it. */
const AGAIN = 400
/** The cells themselves on the clipboard: the page on the website names them the same. */
const CELLS = 'application/x-nexus-sheet+json'

/** How large the grid is, and where each column begins. */
function placesOf(tab: SheetTab, { at, to }: { at: Point; to: Point }, drag?: { column: number; width: number }) {
  const used = usedOf(tab)
  const last = (axis: Axis, most: number) => Math.min(most, Math.max(used[axis], at[axis], to[axis], LEAST[axis]) + ROOM[axis])
  const [rows, columns] = [last('row', SHEET_LIMITS.rows), last('column', SHEET_LIMITS.columns)]
  const wide = (column: number) => (drag?.column === column ? drag.width : widthOf(tab, column))
  const lefts = [0, 0]
  for (let column = 1; column <= columns; column++) lefts.push(lefts[column]! + wide(column))
  const [heldRows, heldColumns] = [Math.min(tab.frozen?.rows ?? 0, rows), Math.min(tab.frozen?.columns ?? 0, columns)]
  return { rows, columns, lefts, heldRows, heldColumns, held: { w: lefts[heldColumns + 1]!, h: heldRows * ROW } }
}
type Places = ReturnType<typeof placesOf>
interface View {
  top: number
  left: number
  w: number
  h: number
}
/** The column at `x`, from the first one's edge. */
function columnAt({ lefts, columns }: Places, x: number): number {
  let [low, high] = [1, columns]
  while (low < high) {
    const middle = (low + high + 1) >> 1
    if (lefts[middle]! <= x) low = middle
    else high = middle - 1
  }
  return low
}

/** One cell. `wide`: how far its words may run on, when the cells after it are empty. */
function Cell({ grid, at, left, top, width, wide, peers, below, children }: { grid: Grid; at: Point; left: number; top: number; width: number; wide?: number; peers: readonly Peer[]; below: boolean; children?: ReactNode }) {
  const { tab, area, state } = grid
  const cell = cellAt(tab, at)
  const value = cell ? grid.values.value(tab.id, addressOf(at)) : null
  const { format = {} } = cell ?? {}
  const active = at.row === state.at.row && at.column === state.at.column
  const selected = within(area, at)
  const others = peers.filter((peer) => within(peer.area, at))
  const named = others.find(({ area: { top: first, left: start } }) => at.row === first && at.column === start)
  const style: CSSProperties = { left, top, width, height: ROW, ...(format.background && { backgroundColor: format.background }) }
  const color = format.color ?? (format.background && inkOn(format.background))
  const words = formatCellValue(value, format)
  return (
    <div
      id={active ? 'sheet-cell' : undefined}
      role="gridcell"
      aria-rowindex={at.row}
      aria-colindex={at.column}
      aria-selected={selected}
      data-cell={addressOf(at)}
      title={isError(value) ? value.message : undefined}
      className={cn('absolute flex items-center border-r border-b border-border px-1.5 text-sm', wide !== undefined && 'border-r-transparent', named && 'z-1')}
      style={style}
    >
      {selected && <span className={cn('pointer-events-none absolute inset-0', active ? 'border-2 border-info' : 'bg-info/10')} />}
      {others.map(({ id, area: { top: first, left: start, bottom, right }, color: hue }) => (
        <span key={id} className={cn('pointer-events-none absolute inset-0', at.row === first && 'border-t-2', at.row === bottom && 'border-b-2', at.column === start && 'border-l-2', at.column === right && 'border-r-2')} style={{ borderColor: hue }} />
      ))}
      {words && (
        <span
          className={cn(
            'min-w-0 flex-1',
            format.wrap ? 'line-clamp-2 leading-none' : 'truncate',
            format.bold && 'font-semibold',
            format.italic && 'italic',
            format.underline && 'underline',
            isError(value) && 'text-destructive',
            typeof value === 'number' && 'tabular-nums',
            format.align === 'center' ? 'text-center' : format.align === 'right' || (!format.align && format.number !== 'text' && alignsRight(value)) ? 'text-right' : 'text-left',
          )}
          style={{ ...(color && { color }), ...(wide && { minWidth: wide - 12 }) }}
        >
          {words}
        </span>
      )}
      {children}
      {named && (
        <span data-peer={named.name} className={cn('pointer-events-none absolute left-0 z-1 max-w-40 truncate rounded-xs px-1.5 text-xs font-medium text-note-ink', below ? 'top-full' : 'bottom-full')} style={{ backgroundColor: named.color }}>
          {named.name}
        </span>
      )}
    </div>
  )
}

/** Where words are typed: in the cell, or over the grid. */
function typingIn(grid: Grid, bar: boolean) {
  return {
    onChange: (event: { target: HTMLTextAreaElement }) => grid.type(event.target.value, bar),
    onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => {
      event.stopPropagation()
      if (event.nativeEvent.isComposing) return
      if (event.key === 'Enter' && event.altKey) {
        const field = event.currentTarget
        event.preventDefault()
        field.setRangeText('\n', field.selectionStart, field.selectionEnd, 'end')
        return grid.type(field.value, bar)
      }
      if (!grid.typingKey({ key: event.key, shift: event.shiftKey })) return
      event.preventDefault()
      grid.focus()
    },
    onBlur: () => grid.leave(),
  }
}

function Typing({ grid, width }: { grid: Grid; width: number }) {
  const fieldRef = useRef<HTMLTextAreaElement>(null)
  // Before the browser puts a letter in that takes several keys, such as an accent.
  useLayoutEffect(() => {
    const field = fieldRef.current!
    field.focus({ preventScroll: true })
    field.setSelectionRange(field.value.length, field.value.length)
  }, [])
  return (
    <textarea
      ref={fieldRef}
      aria-label={`Contents of ${addressOf(grid.state.at)}`}
      value={grid.state.typing?.text ?? ''}
      rows={1}
      spellCheck={false}
      {...typingIn(grid, false)}
      className="selectable absolute top-0 left-0 z-30 field-sizing-content max-h-48 resize-none bg-background px-1.5 py-1 text-sm leading-5 text-foreground shadow-pop ring-2 ring-info outline-none"
      style={{ minWidth: width, minHeight: ROW, maxWidth: Math.max(width, 420) }}
    />
  )
}

/** What is selected, and what its cell holds: the formula, and not what it comes to. */
function Contents({ grid }: { grid: Grid }) {
  const { typing, at } = grid.state
  const typed = typingIn(grid, true)
  return (
    <div className="flex min-h-8 shrink-0 items-start border-b border-border text-sm">
      <span aria-label="Selected cells" className="w-24 shrink-0 truncate border-r border-border px-3 py-1.5 leading-5 text-muted-foreground tabular-nums">
        {grid.name}
      </span>
      <textarea
        aria-label="Contents"
        readOnly={grid.readonly}
        value={typing ? typing.text : inputOf(cellAt(grid.tab, at))}
        rows={1}
        spellCheck={false}
        {...typed}
        onFocus={() => grid.state.typing || grid.type(undefined, true)}
        className="selectable field-sizing-content max-h-24 min-w-0 flex-1 resize-none bg-transparent px-3 py-1.5 leading-5 text-foreground outline-none"
      />
    </div>
  )
}

/** The edge of a column's name: pulled, it makes the column wider. */
function Edge({ column, width, onDrag, onDone }: { column: number; width: number; onDrag(width: number): void; onDone(width: number | undefined): void }) {
  const fromRef = useRef<{ x: number; now: number }>(undefined)
  const move = (event: PointerEvent) => {
    const from = fromRef.current
    if (!from) return
    from.now = Math.min(SHEET_LIMITS.maxWidth, Math.max(SHEET_LIMITS.minWidth, width + event.clientX - from.x))
    onDrag(from.now)
  }
  const end = (keep: boolean) => {
    const from = fromRef.current
    fromRef.current = undefined
    if (from) onDone(keep && from.now !== width ? from.now : undefined)
  }
  // The width it had when the press began stays the one that is counted from.
  return (
    <span
      data-edge={columnName(column)}
      className="absolute inset-y-0 -right-1 z-1 w-2 cursor-col-resize touch-none hover:bg-info/40"
      onPointerDown={(event) => {
        event.stopPropagation()
        event.preventDefault()
        event.currentTarget.setPointerCapture(event.pointerId)
        fromRef.current = { x: event.clientX, now: width }
      }}
      onPointerMove={move}
      onPointerUp={() => end(true)}
      onPointerCancel={() => end(false)}
    />
  )
}

/** In the open list of a cell: that is under the grid for React, and over it on the page. */
const elsewhere = (event: { currentTarget: Element; target: EventTarget }) => !event.currentTarget.contains(event.target as Node)

/** `onSave`: the person asks for a version now. */
export function Surface({ grid, onSave }: { grid: Grid; onSave?(): void }) {
  const state = useSyncExternalStore(grid.subscribe, () => grid.state)
  const { at, to, typing, choosing, look, peers } = state
  const { tab, area } = grid
  const boxRef = useRef<HTMLDivElement>(null)
  const [view, setView] = useState<View>({ top: 0, left: 0, w: 1000, h: 600 })
  /** `from`: how wide it was. */
  const [drag, setDrag] = useState<{ column: number; width: number; from: number }>()
  const places = useMemo(() => placesOf(tab, { at, to }, drag), [tab, at, to, drag])
  const { rows, columns, lefts, heldRows, heldColumns, held } = places
  const pullRef = useRef<Axis | 'cells'>(undefined)
  const tapRef = useRef({ name: '', at: 0 })

  useEffect(() => {
    const box = boxRef.current!
    const leave = grid.onFocus(() => box.focus({ preventScroll: true }))
    const sizes = new ResizeObserver(() => setView((was) => ({ ...was, w: box.clientWidth, h: box.clientHeight })))
    sizes.observe(box)
    const clip = (event: ClipboardEvent) => {
      if (!box.contains(document.activeElement) || document.activeElement instanceof HTMLTextAreaElement || !event.clipboardData) return
      event.preventDefault()
      if (event.type === 'paste') return grid.paste(event.clipboardData.getData('text/plain'), event.clipboardData.getData(CELLS))
      const { text, cells } = grid.copy(event.type === 'cut')
      event.clipboardData.setData('text/plain', text)
      event.clipboardData.setData(CELLS, cells)
    }
    const all = ['copy', 'cut', 'paste'] as const
    all.forEach((name) => document.addEventListener(name, clip))
    box.focus({ preventScroll: true })
    return () => {
      sizes.disconnect()
      all.forEach((name) => document.removeEventListener(name, clip))
      leave()
    }
  }, [grid])

  const placesRef = useRef(places)
  useLayoutEffect(() => void (placesRef.current = places))
  useLayoutEffect(() => {
    const box = boxRef.current
    if (!look || !box) return
    const now = placesRef.current
    const [top, left, right] = [(look.row - 1) * ROW, now.lefts[look.column] ?? 0, now.lefts[look.column + 1] ?? 0]
    if (look.row > now.heldRows) box.scrollTop = Math.min(top - now.held.h, Math.max(box.scrollTop, top + ROW + HEAD.h - box.clientHeight))
    // A column wider than the view shows its beginning.
    if (look.column > now.heldColumns) box.scrollLeft = Math.min(left - now.held.w, Math.max(box.scrollLeft, right + HEAD.w - box.clientWidth))
  }, [look])

  const key = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.nativeEvent.isComposing || elsewhere(event)) return
    const mod = event.metaKey || event.ctrlKey
    if (mod && onSave && event.key.toLowerCase() === 's') return (event.preventDefault(), onSave())
    if (grid.key({ key: event.key, mod, shift: event.shiftKey, alt: event.altKey })) event.preventDefault()
  }

  /** What is at a place on the screen: over the names, it is the row or the column. */
  const under = (event: { clientX: number; clientY: number }) => {
    const box = boxRef.current!
    const { x, y } = box.getBoundingClientRect()
    const [left, top] = [event.clientX - x, event.clientY - y]
    const [across, down] = [left - HEAD.w, top - HEAD.h]
    const column = columnAt(places, Math.max(0, across < held.w && box.scrollLeft >= 0 && across >= 0 ? across : across + box.scrollLeft))
    const row = Math.min(rows, Math.max(1, Math.floor((down < held.h && down >= 0 ? down : down + box.scrollTop) / ROW) + 1))
    return { inside: left < box.clientWidth && top < box.clientHeight, place: { row, column }, on: across < 0 && down < 0 ? 'all' : down < 0 ? 'column' : across < 0 ? 'row' : 'cells' } as const
  }
  const choose = ({ on, place }: ReturnType<typeof under>, more: boolean) => {
    if (on === 'all') grid.all()
    else if (on === 'cells') grid.select(place, more)
    else grid.line(on, place[on], more)
  }
  const down = (event: PointerEvent<HTMLDivElement>) => {
    // A finger moves the sheet. What it presses comes as a click.
    if (elsewhere(event) || event.button !== 0 || event.pointerType === 'touch' || event.target instanceof HTMLTextAreaElement) return
    const found = under(event)
    if (!found.inside) return
    // The button of a list selects its cell by itself, as it opens.
    if ((event.target as Element).closest('[data-list]')) return
    event.preventDefault()
    grid.leave()
    choose(found, event.shiftKey)
    grid.focus()
    if (found.on === 'all') return
    pullRef.current = found.on
    event.currentTarget.setPointerCapture(event.pointerId)
  }
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const pull = pullRef.current
    if (!pull) return
    const { place } = under(event)
    if (pull === 'cells' ? place.row !== to.row || place.column !== to.column : place[pull] !== to[pull]) choose({ inside: true, on: pull, place }, true)
  }
  const click = (event: { currentTarget: Element; target: EventTarget; nativeEvent: Event; clientX: number; clientY: number }) => {
    if (elsewhere(event) || (event.nativeEvent as globalThis.PointerEvent).pointerType !== 'touch' || event.target instanceof HTMLTextAreaElement || (event.target as Element).closest('[data-list]')) return
    const found = under(event)
    const name = addressOf(found.place)
    const again = tapRef.current.name === name && Date.now() - tapRef.current.at < AGAIN
    tapRef.current = { name, at: Date.now() }
    grid.leave()
    choose(found, false)
    if (again && found.on === 'cells') grid.enter()
    else grid.focus()
  }

  const first = { row: Math.max(heldRows + 1, Math.floor((view.top + held.h) / ROW) + 1 - AHEAD.row), column: Math.max(heldColumns + 1, columnAt(places, view.left + held.w) - AHEAD.column) }
  const last = { row: Math.min(rows, Math.ceil((view.top + view.h) / ROW) + AHEAD.row), column: Math.min(columns, columnAt(places, view.left + view.w) + AHEAD.column) }
  const seen = Math.floor((view.top + held.h) / ROW) + 1
  const here = peers.filter((peer) => peer.tab === tab.id)

  /** The cells of a row from one column to another. */
  const cells = (row: number, from: number, end: number, y: number) => {
    const all: ReactNode[] = []
    /** Up to there the words of a cell run on over the empty ones after it. */
    let covered = 0
    for (let column = from; column <= end; column++) {
      const place = { row, column }
      const cell = cellAt(tab, place)
      const width = lefts[column + 1]! - lefts[column]!
      let wide = column < covered ? 0 : undefined
      if (typeof cell?.value === 'string' && !cell.format?.wrap && (cell.format?.align ?? 'left') === 'left') {
        const needs = cell.value.length * LETTER + 12
        let next = column + 1
        while (next <= end && lefts[next]! - lefts[column]! < needs && !isFilled(cellAt(tab, { row, column: next }))) next++
        if (next > column + 1) {
          wide = lefts[next]! - lefts[column]!
          covered = next - 1
        }
      }
      const active = row === at.row && column === at.column
      const options = optionsAt(tab, place)
      all.push(
        <Cell key={column} grid={grid} at={place} left={HEAD.w + lefts[column]!} top={y} width={width} wide={wide} peers={here} below={row <= Math.max(1, row > heldRows ? seen : 1)}>
          {options && !grid.readonly && (
            <Menu open={active && choosing} onOpenChange={(open) => (open ? grid.select(place) : undefined, grid.choose(open))}>
              <MenuTrigger asChild>
                <button type="button" tabIndex={-1} data-list aria-label={`Options of ${addressOf(place)}`} onFocus={() => grid.focus()} className="-mr-1 flex size-5 shrink-0 items-center justify-center rounded-xs text-icon hover:bg-hover">
                  <Icon icon={ChevronDown} size={12} />
                </button>
              </MenuTrigger>
              <MenuContent align="end">
                {options.map((option) => (
                  <MenuCheckItem key={option} checked={String(cell?.value ?? '') === option} onSelect={() => grid.pick(option)}>
                    {option}
                  </MenuCheckItem>
                ))}
              </MenuContent>
            </Menu>
          )}
          {active && typing && !typing.bar && <Typing grid={grid} width={width} />}
        </Cell>,
      )
    }
    return all
  }
  const names = (from: number, end: number) =>
    Array.from({ length: Math.max(0, end - from + 1) }, (_, n) => from + n).map((column) => (
      <div
        key={column}
        role="columnheader"
        className={cn('absolute top-0 flex items-center justify-center border-r border-b border-border text-xs text-muted-foreground', column >= area.left && column <= area.right && 'bg-selected text-foreground')}
        style={{ left: HEAD.w + lefts[column]!, width: lefts[column + 1]! - lefts[column]!, height: HEAD.h }}
      >
        {columnName(column)}
        {!grid.readonly && (
          <Edge
            column={column}
            width={drag?.column === column ? drag.from : widthOf(tab, column)}
            onDrag={(width) => setDrag((was) => ({ column, width, from: was?.from ?? widthOf(tab, column) }))}
            onDone={(width) => {
              if (width !== undefined) grid.widen(column, width)
              setDrag(undefined)
            }}
          />
        )}
      </div>
    ))
  const numbers = (from: number, end: number) =>
    Array.from({ length: Math.max(0, end - from + 1) }, (_, n) => from + n).map((row) => (
      <div
        key={row}
        role="rowheader"
        className={cn('absolute left-0 flex items-center justify-center border-r border-b border-border text-xs text-muted-foreground tabular-nums', row >= area.top && row <= area.bottom && 'bg-selected text-foreground')}
        style={{ top: HEAD.h + (row - 1) * ROW, width: HEAD.w, height: ROW }}
      >
        {row}
      </div>
    ))
  const lines = (from: number, end: number) => Array.from({ length: Math.max(0, end - from + 1) }, (_, n) => from + n)
  const rowAt = (row: number) => HEAD.h + (row - 1) * ROW

  return (
    <div className="flex h-full flex-col">
      <Contents grid={grid} />
      <div
        ref={boxRef}
        role="grid"
        aria-label={`${tab.name}, ${grid.name}`}
        aria-rowcount={rows}
        aria-colcount={columns}
        aria-multiselectable
        aria-activedescendant="sheet-cell"
        tabIndex={0}
        onKeyDown={key}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={() => (pullRef.current = undefined)}
        onPointerCancel={() => (pullRef.current = undefined)}
        onClick={click}
        onDoubleClick={(event) => !elsewhere(event) && !(event.target instanceof HTMLTextAreaElement) && under(event).on === 'cells' && !choosing && grid.enter()}
        onScroll={({ currentTarget: box }) => setView((was) => ({ ...was, top: box.scrollTop, left: box.scrollLeft }))}
        className="relative min-h-0 flex-1 cursor-cell overflow-auto overscroll-contain bg-background outline-none select-none focus-visible:shadow-none"
      >
        <div className="relative" style={{ width: HEAD.w + lefts[columns + 1]!, height: HEAD.h + rows * ROW }}>
          <div className="sticky top-0 z-20 h-0">
            <div className={cn('absolute inset-x-0 top-0 bg-background', heldRows > 0 && 'border-b border-ring-control-hover')} style={{ height: HEAD.h + held.h }}>
              <div className="bg-surface" style={{ height: HEAD.h }} />
            </div>
            {names(first.column, last.column)}
            {lines(1, heldRows).map((row) => (
              <div key={row} role="row" className="contents">
                {cells(row, first.column, last.column, rowAt(row))}
              </div>
            ))}
            <div className="sticky left-0 z-10 size-0">
              <div className={cn('absolute top-0 left-0 bg-background', heldRows > 0 && 'border-b border-ring-control-hover', heldColumns > 0 && 'border-r')} style={{ width: HEAD.w + held.w, height: HEAD.h + held.h }}>
                <div className="border-b border-border bg-surface" style={{ height: HEAD.h }} />
              </div>
              <div className="absolute top-0 left-0 border-r border-b border-border bg-surface" style={{ width: HEAD.w, height: HEAD.h }} />
              {names(1, heldColumns)}
              {numbers(1, heldRows)}
              {lines(1, heldRows).map((row) => (
                <div key={row} role="row" className="contents">
                  {cells(row, 1, heldColumns, rowAt(row))}
                </div>
              ))}
            </div>
          </div>
          <div className="sticky left-0 z-10 size-0">
            <div className={cn('absolute top-0 left-0 bg-background', heldColumns > 0 && 'border-r border-ring-control-hover')} style={{ width: HEAD.w + held.w, height: HEAD.h + rows * ROW }}>
              <div className="h-full bg-surface" style={{ width: HEAD.w }} />
            </div>
            {numbers(first.row, last.row)}
            {lines(first.row, last.row).map((row) => (
              <div key={row} role="row" className="contents">
                {cells(row, 1, heldColumns, rowAt(row))}
              </div>
            ))}
          </div>
          {lines(first.row, last.row).map((row) => (
            <div key={row} role="row" className="contents">
              {cells(row, first.column, last.column, rowAt(row))}
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}
