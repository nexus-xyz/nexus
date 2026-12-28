import { type KeyboardEvent, type MouseEvent, useLayoutEffect, useRef } from 'react'

// When a press on a button that allows something counts. A card can come up under a press that was meant for something
// else (GPUI: crates/nexus-desktop-ui/src/aimed.rs, approval_keys.rs).

/** How long a card is on screen before a key allows, in ms. */
export const ARMING = 600
/** The same for a click, which may have been on its way to what was there before. */
export const AIMING = 350

/** When the window last came up. Its cards came up with it, however long they were there before. */
let cameUp = -Infinity
/** A window that was hidden is in view, such as Ask Nexus on its shortcut: it can come up under the pointer. */
export const windowCameUp = (at = performance.now()) => void (cameUp = at)
if (typeof document !== 'undefined') document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && windowCameUp())

/** Whether a press at `at` may allow. A held key never does. */
export const mayAllow = ({ since, whole }: { since: number; whole: boolean }, at = performance.now(), repeat = false) => whole && !repeat && at - Math.max(since, cameUp) >= ARMING

/** Whether a click with the mouse may allow. */
export const mayClick = (since: number, at = performance.now()) => at - Math.max(since, cameUp) >= AIMING

/**
 * The guard for a button that allows something, for a view without a card's own guard (Card.tsx): a click that was on
 * its way, the second click of a pair and a held key allow nothing. `now`: what the button allows and where it is. When
 * that changes, it waits again, as a new button does.
 */
export function useAim(now: string | undefined, whole = true) {
  const since = useRef(Infinity)
  useLayoutEffect(() => void (since.current = performance.now()), [now, whole])
  return (allow: () => void) => ({
    onKeyDown: (event: KeyboardEvent) => {
      if ((event.key === 'Enter' || event.key === ' ') && !mayAllow({ since: since.current, whole }, undefined, event.repeat)) event.preventDefault()
    },
    onClick: (event: MouseEvent) => {
      if (whole && mayClick(since.current) && (event.detail === 1 || mayAllow({ since: since.current, whole }))) allow()
    },
  })
}
