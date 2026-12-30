import { type ReactNode, type RefObject, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import type { SidebarRow } from '@shared/view-models'
import { useDrag } from '../drag'
import { toggleShowAll, useArrangement } from '@/models/sessions'
import { AnimatedList } from '@/ui'
import { asksYou } from '../rows'

/** Whether a list has a "Show more" or "Show less" under it. `all`: the person asked to see all of it. */
export const showsMore = ({ hidden, cut }: { hidden: number; cut: boolean }, all: boolean) => hidden > 0 || (all && cut)

/** Under a list that is cut, or would be: the rest of it. */
export const ShowMore = ({ group, hidden, cut }: { group: string; hidden: number; cut: boolean }) => {
  const all = useArrangement((s) => s.showAll.includes(group))
  if (!showsMore({ hidden, cut }, all)) return null
  return (
    <button type="button" onClick={() => toggleShowAll(group)} className="transition-state flex h-line w-full items-center rounded-control pl-8 text-sm text-faint hover:bg-hover hover:text-foreground">
      {hidden > 0 ? `Show ${hidden} more` : 'Show less'}
    </button>
  )
}

/** Rows in a block: about a screen. */
const BLOCK = 25
/** Up to here all rows are in the page. */
export const FEW = 60

/**
 * The sessions of a list. They come, go and change place softly, but for `still`. In a long one, a block of rows far from what the person sees is one empty box of the same
 * height. It still says which sessions it stands for: a selection with Shift and the "need you" pill read the page.
 */
export function Rows({ rows, still, children }: { rows: readonly SidebarRow[]; still?: boolean; children(row: SidebarRow): ReactNode }) {
  if (rows.length <= FEW) return <AnimatedList still={still}>{rows.map(children)}</AnimatedList>
  return Array.from({ length: Math.ceil(rows.length / BLOCK) }, (_, at) => (
    <Block key={at} rows={rows.slice(at * BLOCK, (at + 1) * BLOCK)} first={at === 0}>
      {children}
    </Block>
  ))
}

/** What is so far from what the person sees is drawn ahead, in px. */
const AHEAD = 600

/** Boxes that wait to be drawn: those in the window, then those near it. A list that arrives would hold the page for as long as all of it takes. */
const turns: [seen: (() => void)[], near: (() => void)[]] = [[], []]
let running = false
/** So much of a frame goes to them, in ms. The first one in a frame is always drawn. */
const SHARE = 6

function soon(draw: () => void, seen: boolean) {
  turns[seen ? 0 : 1].push(draw)
  if (running) return
  running = true
  setTimeout(next)
}
function next() {
  const end = performance.now() + SHARE
  do {
    const draw = turns[0].shift() ?? turns[1].shift()
    // Now, so that the clock says what it took.
    if (draw) flushSync(draw)
  } while ((turns[0].length || turns[1].length) && performance.now() < end)
  running = turns[0].length + turns[1].length > 0
  if (running) requestAnimationFrame(() => setTimeout(next))
}

/**
 * Whether `box`, which stands for `rows`, is near what the person sees. `first`: it is, as far as one can tell before the
 * page is laid out, so it is drawn with the first picture.
 */
export function useNear(box: RefObject<HTMLElement | null>, first: boolean, rows: readonly SidebarRow[]): boolean {
  const [near, setNear] = useState(first)
  // In step with the page, for what waits its turn below.
  const wanted = useRef(first)
  // The browser ends a drag whose row leaves the page.
  const dragged = useDrag((s) => s.kind === 'session' && rows.some(({ id }) => id === s.id))
  useEffect(() => {
    const block = box.current!
    let arrives = true
    const seen = new IntersectionObserver(
      (all) => {
        const now = all.at(-1)!
        // The row with the focus stays, so the keyboard goes on from it. So does one whose menu is open.
        wanted.current = now.isIntersecting || block.contains(document.activeElement) || !!block.querySelector('[data-state=open]')
        const { top, bottom } = now.rootBounds ?? now.boundingClientRect
        const shows = now.boundingClientRect.bottom > top + AHEAD && now.boundingClientRect.top < bottom - AHEAD
        // The person went there: at once, or they would see an empty box. What arrives with a list takes its turn.
        if (!wanted.current || (shows && !arrives)) setNear(wanted.current)
        else soon(() => wanted.current && block.isConnected && setNear(true), shows)
        arrives = false
      },
      { root: block.closest('.scroll-y'), rootMargin: `${AHEAD}px 0px` },
    )
    seen.observe(block)
    return () => seen.disconnect()
  }, [box])
  return near || dragged
}

/** The sessions in a box that is not drawn: a selection reads which they are, and the "need input" pill where they stand. `top`: where the first one is, in CSS. */
export const Away = ({ rows, top = '0px' }: { rows: readonly SidebarRow[]; top?: string }) =>
  rows.map((row, at) => asksYou(row) && <span key={row.id} data-needs="" className="absolute inset-x-0 h-line" style={{ top: `calc(${top} + ${at} * var(--spacing-line))` }} />)
export const idsOf = (rows: readonly SidebarRow[]) => rows.map(({ id }) => id).join(' ')

function Block({ rows, first, children }: { rows: readonly SidebarRow[]; first: boolean; children(row: SidebarRow): ReactNode }) {
  const box = useRef<HTMLDivElement>(null)
  const shown = useNear(box, first, rows)
  return (
    <div ref={box} className="relative" style={shown ? undefined : { height: `calc(${rows.length} * var(--spacing-line))` }} data-away={shown ? undefined : idsOf(rows)}>
      {shown ? rows.map(children) : <Away rows={rows} />}
    </div>
  )
}
