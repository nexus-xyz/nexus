import { createContext, createElement, useCallback, useContext, useLayoutEffect, useState } from 'react'

const GAP = 6
/** From the window's edge. */
export const EDGE = 12

/** `top`, `below`: the room over and under the button. */
export const gapFor = ({ top, below, need }: { top: number; below: number; need?: number }) => (need ? Math.min(GAP, Math.max(top, below) - EDGE - need) : GAP)

/**
 * How far what opens stays from its button. `need`: it wants to be this tall at least, and in a window with no room for
 * that it covers its button. For the inside of a portal: it measures once, as it opens.
 */
export function useGap(need?: number): number {
  const [gap, setGap] = useState(GAP)
  useLayoutEffect(() => {
    const button = need && document.querySelector('[aria-haspopup="dialog"][data-state="open"]')
    if (!button) return
    const { top, bottom } = button.getBoundingClientRect()
    // eslint-disable-next-line react-hooks/set-state-in-effect -- measured once as it opens, before the first paint
    setGap(gapFor({ top, below: window.innerHeight - bottom, need }))
  }, [need])
  return gap
}

/** Which way everything that opens from a message box goes. Only the box says it, by where it is. */
export const BoxSide = createContext<'top' | 'bottom' | undefined>(undefined)

/** With less room than this on the box's side, a menu goes to the other one. */
const LEAST = 200
/** What opens is no taller than this by itself. */
const MOST = 560

/** The height that keeps it on the box's side. Undefined: it needs none, or that side has no use for it. */
export const roomFor = ({ side, top, below }: { side: 'top' | 'bottom'; top: number; below: number }) => {
  const room = (side === 'top' ? top : below) - GAP - EDGE
  return room >= LEAST && room < MOST ? room : undefined
}

/**
 * For the inside of what opens. In a message box it gives the side, and `mark`, the ref of a hidden child: what opens is
 * made no taller than the room there before it is placed, and scrolls. So a long list does not jump over its button.
 */
export function useBoxSide() {
  const side = useContext(BoxSide)
  const mark = useCallback(
    (one: HTMLElement | null) => {
      const box = one?.parentElement
      const button = side && box && document.querySelector(`[aria-controls="${box.id}"]`)
      if (!button) return
      const { top, bottom } = button.getBoundingClientRect()
      const room = roomFor({ side, top, below: window.innerHeight - bottom })
      if (!room) return
      box.style.maxHeight = `${room}px`
      if (getComputedStyle(box).overflowY === 'visible') box.style.overflowY = 'auto'
    },
    [side],
  )
  return { side, mark: side && createElement('i', { hidden: true, ref: mark }) }
}
