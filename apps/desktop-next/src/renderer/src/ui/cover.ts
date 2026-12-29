import { createContext, useContext, useMemo } from 'react'

// A menu does not block the page. To block it Radix sets `pointer-events: none` on the body, and all of the page is
// styled again, at each open and each close. A clear sheet under the menu takes the press instead. It also keeps the
// wheel and the hover from what is under it.

/** In a dialog the page is blocked already, so a menu there blocks as Radix does: that costs nothing more, and the
 *  dialog's hold on the wheel does not stop its list. */
export const InDialog = createContext(false)

/** For one menu. */
function cover(modal: boolean) {
  let pressed = false
  let before: HTMLElement | null = null
  let content: HTMLElement | null = null
  return {
    modal,
    lay(element: HTMLElement | null) {
      if (!element || modal) return
      content = element
      pressed = false
      before = document.activeElement as HTMLElement | null
      const sheet = document.createElement('div')
      sheet.dataset.cover = ''
      sheet.className = 'fixed inset-0 z-50'
      // The focus stays in the menu until it is gone.
      sheet.addEventListener('pointerdown', (event) => {
        event.preventDefault()
        pressed = true
      })
      // A right-click beside the menu is for what is under it, such as the menu of another row.
      sheet.addEventListener('contextmenu', (event) => {
        event.preventDefault()
        sheet.remove()
        // Once this menu has given the focus back, or the next one has nowhere to give it back to.
        setTimeout(() => document.elementFromPoint(event.clientX, event.clientY)?.dispatchEvent(new MouseEvent('contextmenu', event)))
      })
      // Beside the box that places the menu: under the menu, over all that was there before it.
      element.parentElement!.before(sheet)
      // A closed menu still fades for a moment, and the next press is for the page. The press that closed it is not: its
      // click must find the sheet too.
      const closed = new MutationObserver(() => {
        if (element.dataset.state !== 'closed') return
        if (pressed) sheet.addEventListener('click', () => sheet.remove(), { once: true })
        else sheet.remove()
      })
      closed.observe(element, { attributeFilter: ['data-state'] })
      return () => {
        closed.disconnect()
        sheet.remove()
      }
    },
    /** Radix gives the focus back after Escape, not after a press beside a menu that does not block. */
    back(trigger?: HTMLElement | null) {
      if (pressed) (trigger ?? before)?.focus({ preventScroll: true })
      pressed = false
    },
    /** Something else took the focus, such as a field that came: the menu stays, as one that blocks does. */
    stay(event: Event) {
      // Closed, it only fades: what its item opened has the focus.
      if (content?.dataset.state === 'closed') return
      // Not from another menu, such as one that opens as this one goes: two would take it from each other without end.
      const to = (event as CustomEvent<{ originalEvent: FocusEvent }>).detail.originalEvent.target
      if (modal || (to instanceof Element && to.closest('[role=menu]'))) return
      event.preventDefault()
      content?.focus({ preventScroll: true })
    },
  }
}

/** For a menu: `modal` goes on its root, the rest on its content. */
export function useCover() {
  const modal = useContext(InDialog)
  return useMemo(() => cover(modal), [modal])
}
