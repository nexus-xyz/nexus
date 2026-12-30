import { useVirtualizer } from '@tanstack/react-virtual'
import { type KeyboardEvent, type MouseEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useDark } from '@/lib/useDark'
import { useSharp } from '@/lib/useSharp'
import { navigate } from '@/models/navigation'
import { now } from '@/services/core'
import type { LibraryRow } from '@shared/rest/library'
import { ListMenu } from './Actions'
import { Card, Line } from './Item'
import { pageOf, type Tab, whenOf } from './items'
import { keepTop, useLook } from './look'
import { useOpened } from './opened'
import type { Paper } from './previews'
import { scrolled } from './rush'

// The artifacts of a tab, as cards or as lines. Only those near the window are in the page: there can be a thousand.

const GAP = 20
/** A card is at least so wide. */
const CARD = 230
/** The name and the line under the picture. */
const WORDS = 56
const LINE = 52

export function Rows({ rows, tab, cards }: { rows: readonly LibraryRow[]; tab: Tab; cards: boolean }) {
  const list = useRef<HTMLUListElement>(null)
  /** What scrolls is around this, so a ref to it would come too late for the effects here. */
  const [box] = useState(() => () => list.current?.closest<HTMLElement>('.scroll-y') ?? null)
  const opened = useOpened()
  const [{ width, above }, setPlace] = useState({ width: 0, above: 0 })
  useLayoutEffect(() => {
    const around = box()!
    const look = () => {
      const [mine, all] = [list.current!.getBoundingClientRect(), around.getBoundingClientRect()]
      const next = { width: Math.round(mine.width), above: Math.round(mine.top - all.top + around.scrollTop) }
      setPlace((was) => (was.width === next.width && was.above === next.above ? was : next))
    }
    look()
    const watch = new ResizeObserver(look)
    watch.observe(list.current!)
    // What stands over the list comes and goes, and that makes the whole page taller or shorter.
    watch.observe(around.firstElementChild!)
    return () => watch.disconnect()
  }, [box])

  const columns = cards ? Math.max(1, Math.floor((width + GAP) / (CARD + GAP))) : 1
  /** Whole pixels, so its picture is sharp. What is left over goes between the cards. */
  const wide = Math.floor((width - GAP * (columns - 1)) / columns)
  const step = columns > 1 ? (width - wide) / (columns - 1) : 0
  const height = cards ? Math.round((wide * 5) / 8) + WORDS : LINE
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtual = useVirtualizer({ count: width ? Math.ceil(rows.length / columns) : 0, getScrollElement: box, estimateSize: () => height, gap: cards ? GAP : 0, scrollMargin: above, overscan: cards ? 1 : 8 })
  useLayoutEffect(() => virtual.measure(), [virtual, height])

  // Where the person was, before the first picture.
  const [start] = useState(() => useLook.getState().tops[tab] ?? 0)
  const back = useRef(start > 0)
  useLayoutEffect(() => {
    if (!width || !back.current) return
    back.current = false
    box()!.scrollTop = start
  }, [width, start, box])
  useLayoutEffect(() => {
    const around = box()!
    const keep = () => back.current || keepTop(tab, around.scrollTop)
    around.addEventListener('scrollend', keep)
    // Before the list hears of it and draws the cards.
    const moved = () => scrolled(around.scrollTop)
    around.addEventListener('scroll', moved, { capture: true, passive: true })
    return () => {
      around.removeEventListener('scrollend', keep)
      around.removeEventListener('scroll', moved, { capture: true })
    }
  }, [tab, box])

  const open = (row: LibraryRow) => {
    keepTop(tab, box()!.scrollTop)
    navigate('library', { tab, open: row.key })
  }
  const steady = useSteady(open)

  const keys = (e: KeyboardEvent) => {
    if (!(e.target as HTMLElement).matches('[data-open]') || e.altKey || e.metaKey || e.ctrlKey) return
    const at = Number((e.target as HTMLElement).closest('[data-index]')?.getAttribute('data-index'))
    const step = { ArrowDown: columns, ArrowUp: -columns, ArrowRight: 1, ArrowLeft: -1, Home: -at, End: rows.length - 1 - at }[e.key]
    if (step === undefined || (!cards && /Left|Right/.test(e.key))) return
    e.preventDefault()
    const last = rows.length - 1
    // Down from the last full row goes to the last one, and up from the first stays.
    const next = at + step > last ? (Math.floor(at / columns) < Math.floor(last / columns) ? last : at) : at + step < 0 ? at : at + step
    virtual.scrollToIndex(Math.floor(next / columns))
    // One that was far away is in the page a frame or two later.
    const focus = (tries: number) => {
      const card = list.current?.querySelector<HTMLElement>(`[data-index="${next}"] [data-open]`)
      if (card) card.focus({ preventScroll: true })
      else if (tries) requestAnimationFrame(() => focus(tries - 1))
    }
    requestAnimationFrame(() => focus(10))
  }

  const [aimed, setAimed] = useState<LibraryRow>()
  const aim = (e: MouseEvent) => {
    const row = rows[Number((e.target as HTMLElement).closest('[data-index]')?.getAttribute('data-index') ?? -1)]
    // Between two cards, or on a link that was turned off, there is nothing to do.
    if (!row || row.revoked) e.stopPropagation()
    else setAimed(row)
  }

  const paper = usePaper(wide, height - WORDS)
  const time = now()
  const One = cards ? Card : Line
  return (
    <ListMenu row={aimed ?? rows[0]!}>
      <ul ref={list} onContextMenuCapture={aim} aria-label="Artifacts" onKeyDown={keys} className="relative" style={{ height: virtual.getTotalSize() }}>
        {virtual.getVirtualItems().flatMap((line) =>
          rows.slice(line.index * columns, (line.index + 1) * columns).map((row, at) => (
            <One key={row.key} row={row} paper={paper} index={line.index * columns + at} canvas={opened[pageOf(row)]?.canvas} when={whenOf(row, tab, opened, time)} unmarked={(tab === 'org' && row.reach === 'org') || (tab === 'shared' && row.reach === 'some')} onOpen={steady} {...placeOf(cards, Math.round(at * step), line.start - above, wide, height)} />
          )),
        )}
      </ul>
    </ListMenu>
  )
}

const places = new Map<string, { style: { transform: string; width: number | string; height: number } }>()
/** The same object for the same place: a card that did not move is not drawn again. */
function placeOf(cards: boolean, x: number, y: number, width: number, height: number) {
  const key = `${cards} ${x} ${y} ${width} ${height}`
  let place = places.get(key)
  if (!place) {
    if (places.size > 2_000) places.clear()
    places.set(key, (place = { style: { transform: `translate(${x}px, ${y}px)`, width: cards ? width : 'calc(100% + 16px)', height } }))
  }
  return place
}

/** Asked once for all cards. While the window changes its size the pictures stay as they are, and are made again when it rests. */
export function usePaper(wide: number, high: number): Paper {
  const [dark, sharp] = [useDark(), useSharp()]
  const [rested, setRested] = useState([wide, high] as const)
  // The first size counts at once: nothing is there yet.
  const first = rested[0] <= 0
  useEffect(() => {
    if (rested[0] === wide && rested[1] === high) return
    const timer = setTimeout(() => setRested([wide, high]), first ? 0 : 150)
    return () => clearTimeout(timer)
  }, [wide, high, rested, first])
  return useMemo(() => ({ card: [wide, high], size: first ? [wide, high] : rested, dark, sharp }), [first, wide, high, rested, dark, sharp])
}

/** The same function each time, which does what the last one does. */
function useSteady<A extends unknown[]>(run: (...args: A) => void) {
  const last = useRef(run)
  useLayoutEffect(() => void (last.current = run))
  const [steady] = useState(() => (...args: A) => last.current(...args))
  return steady
}
