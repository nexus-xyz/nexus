import { createContext, useContext, useMemo, useRef } from 'react'

// A menu gives the focus back when it is gone. An item that moves the focus, such as Rename, must run after that.

const AfterClose = createContext<(run: () => void) => void>((run) => run())
export const AfterCloseProvider = AfterClose.Provider

/** A list gives the focus back a moment after it closed. A person who is in another place by then stays there: the keys
 *  they type would go to the button. For `onCloseAutoFocus`. */
export function stayWhereTheyAre(event: Event) {
  const now = document.activeElement
  if (now && now !== document.body) event.preventDefault()
}

/** For the menu: `keep` goes in the provider, `onCloseAutoFocus` on the content. */
export function useAfterClose() {
  const next = useRef<(() => void) | undefined>(undefined)
  return useMemo(
    () => ({
      keep: (run: () => void) => void (next.current = run),
      onCloseAutoFocus: (event: Event) => {
        stayWhereTheyAre(event)
        const run = next.current
        next.current = undefined
        if (run) setTimeout(run)
      },
    }),
    [],
  )
}

/** For an item: `onSelect` as it is, or run once the menu is gone. */
export function useSelect(onSelect: (() => void) | undefined, movesFocus: boolean | undefined) {
  const later = useContext(AfterClose)
  return movesFocus && onSelect ? () => later(onSelect) : onSelect
}
