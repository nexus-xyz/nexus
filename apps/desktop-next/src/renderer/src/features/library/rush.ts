import { useEffect, useState } from 'react'

// On a computer that falls behind, a card that a fast scroll passes stays plain: its ground and its name. It gets the
// rest when the scroll slows down. A computer that keeps up never has a rush, however fast the scroll is.

/** Longer than two frames: the page came late. */
const LATE = 34
/** So long after a late frame the computer counts as busy. */
const BUSY = 600
/** Px in a ms. A card passes in a tenth of a second, and nobody reads it. */
const FAST = 2.5
/** Without a scroll for so long, it has come to rest. */
const REST = 90

let last = { at: -Infinity, top: 0 }
let busyUntil = -Infinity
let rushing = false
let ends: ReturnType<typeof setTimeout> | undefined
const waiting = new Set<() => void>()

/** Those that wait get the rest a few in each frame, not all in one. */
function fill() {
  if (rushing) return
  for (const go of [...waiting].slice(0, 3)) {
    waiting.delete(go)
    go()
  }
  if (waiting.size) requestAnimationFrame(fill)
}

/** Called for each scroll, before the cards for it are drawn. */
export function scrolled(top: number, at = performance.now()): boolean {
  const gap = at - last.at
  const speed = Math.abs(top - last.top) / Math.max(gap, 1)
  // After a stop the time says nothing about the computer.
  const goesOn = gap < 250
  if (goesOn && gap > LATE) busyUntil = at + BUSY
  const was = rushing
  rushing = goesOn && at < busyUntil && speed > FAST
  last = { at, top }
  clearTimeout(ends)
  if (rushing)
    ends = setTimeout(() => {
      rushing = false
      fill()
    }, REST)
  else if (was) fill()
  return rushing
}

/** False for a card that came in a rush, until there is room for the rest of it. */
export function useRoom(): boolean {
  const [room, setRoom] = useState(() => !rushing)
  useEffect(() => {
    if (room) return
    const go = () => setRoom(true)
    waiting.add(go)
    if (!rushing) fill()
    return () => void waiting.delete(go)
  }, [room])
  return room
}
