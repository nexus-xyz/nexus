// The page belongs to somebody who is no longer the one signed in at this browser. All of it goes, at once: what shows,
// and with the new document all that is in memory. What the person typed stays kept under their own name (models/kept.ts).

const AT = 'nexus.startedOverAt'
/** A second time sooner than this is a loop: the website's answers do not fit each other. */
const AGAIN = 5_000

let over = false

/** Without a storage nobody can tell, so the person presses the button themselves. */
function firstTime(): boolean {
  try {
    const last = Number(sessionStorage.getItem(AT) ?? 0)
    sessionStorage.setItem(AT, String(Date.now()))
    return Date.now() - last >= AGAIN
  } catch {
    return false
  }
}

/** Takes everything off the screen. The app behind it draws nothing any more. */
export function clearScreen(): HTMLElement {
  over = true
  document.title = 'Nexus'
  const cover = document.createElement('div')
  cover.style.cssText = 'position: fixed; inset: 0; z-index: 2147483647; background: Canvas; color: CanvasText; padding: 64px 32px; font: 14px system-ui'
  // Panels and menus are in the body too, beside the app's own root.
  document.body.replaceChildren(cover)
  return cover
}

export function startOver(): void {
  if (over) return
  const cover = clearScreen()
  if (firstTime()) return location.reload()
  const again = Object.assign(document.createElement('button'), { textContent: 'Reload', onclick: () => location.reload() })
  again.style.cssText = 'display: block; margin-top: 16px; font: inherit'
  cover.append('Another person signed in to Nexus in this browser.', again)
  cover.setAttribute('role', 'alert')
}
