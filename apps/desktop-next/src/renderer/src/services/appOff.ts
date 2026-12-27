import { isLeaving, stays, type Unkept, writeDown } from './leaving'

// The organization no longer has the app (docs/WEB.md, "The way back"): the website answers `app_off`. What is not sent
// is written down first, then the website's own page opens at this address. Only the website's page loads this (siteParts.ts).

const AT = 'nexus.leftAt'
/** A second time sooner than this is a loop: the website said no, and gave this page again. */
const AGAIN = 60_000

/** The website's own page at this address, whoever has the app. */
export function websiteView(href: string): string {
  const url = new URL(href)
  url.searchParams.set('view', 'website')
  return `${url.pathname}${url.search}${url.hash}`
}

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

/** What stands in a field and in nothing that this browser keeps, such as a comment that is half written. */
function loose(): Unkept[] {
  let all = ''
  try {
    all = Object.entries(localStorage).flatMap(([key, value]: [string, string]) => (key.startsWith('nexus.kept/') ? [value] : [])).join('\n')
  } catch {
    // Then nothing is kept.
  }
  return [...document.querySelectorAll('textarea')]
    .filter((at) => at.value.trim() && !at.readOnly && !at.closest('.xterm') && !all.includes(JSON.stringify(at.value.trim()).slice(1, -1)))
    .map(({ value }) => ({ name: 'What you were writing', text: value }))
}

const add = <K extends keyof HTMLElementTagNameMap>(to: Element, tag: K, css: string, more: Partial<HTMLElementTagNameMap[K]> = {}) => {
  const made = Object.assign(document.createElement(tag), more)
  made.style.cssText = css
  to.append(made)
  return made
}

let cover: HTMLElement | undefined
/** Lies over the app, so that nothing more is typed that would be lost. It is no view: the app's own parts may not load any more. */
function hide(): HTMLElement {
  cover = add(document.body, 'div', 'position: fixed; inset: 0; z-index: 2147483647; overflow: auto; background: Canvas; color: CanvasText; padding: 64px 32px; font: 14px/1.5 system-ui; pointer-events: auto')
  document.getElementById('root')?.setAttribute('inert', '')
  return cover
}

const BUTTON = 'font: inherit; padding: 4px 12px'
/** Until the person has seen it and goes on. */
function told(at: HTMLElement, left: readonly Unkept[]): Promise<void> {
  at.setAttribute('role', 'alertdialog')
  at.setAttribute('aria-label', 'Before you go on')
  const box = add(at, 'div', 'max-width: 560px; margin: 0 auto')
  add(box, 'h1', 'font-size: 18px; margin: 0 0 8px', { textContent: "Some of your work couldn't be saved" })
  add(box, 'p', 'margin: 0 0 16px', { textContent: 'Your organization goes back to the earlier Nexus page. Your other unsent messages are saved in this browser. Keep a copy of these before you continue:' })
  const list = add(box, 'ul', 'list-style: none; margin: 0 0 24px; padding: 0')
  for (const { name, text, file } of left) {
    const row = add(list, 'li', 'margin: 0 0 12px')
    add(row, 'div', 'font-weight: 600; overflow-wrap: anywhere', { textContent: name })
    if (text) add(row, 'textarea', 'box-sizing: border-box; width: 100%; font: inherit; margin-top: 4px', { value: text, readOnly: true, rows: 4, ariaLabel: name })
    if (file) add(row, 'a', 'color: LinkText', { textContent: 'Download', href: URL.createObjectURL(file), download: name, ariaLabel: `Download ${name}` })
  }
  return new Promise((go) => add(box, 'button', BUTTON, { textContent: 'Continue', onclick: () => go() }).focus())
}

/** The person is somebody else now, or signed out: what this shows is not theirs. */
export function dropCover() {
  cover?.remove()
  cover = undefined
  document.getElementById('root')?.removeAttribute('inert')
  stays()
}

/** Once: every call hears the same no. */
export async function leaveForWebsite(): Promise<void> {
  if (isLeaving()) return
  // It writes what it can before this answers, then the cover comes.
  const written = writeDown()
  const lost = loose()
  const mine = hide()
  const left = [...(await written), ...lost]
  if (cover !== mine) return
  if (left.length) await told(mine, left)
  if (cover !== mine) return
  const to = websiteView(location.href)
  if (firstTime()) return location.replace(to)
  mine.replaceChildren()
  mine.setAttribute('role', 'alert')
  add(mine, 'p', 'margin: 0 0 16px', { textContent: 'Your organization goes back to the earlier Nexus page. Your unsent messages are saved in this browser.' })
  add(mine, 'button', BUTTON, { textContent: 'Open it', onclick: () => location.replace(to) })
}
