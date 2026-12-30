import { messageBox } from '../models/box'

// Where typing goes. This is the one place that says it, so no view has its own rule:
// the cursor never stays nowhere, a letter typed beside every field lands in the message box, or in the search of Settings,
// and Escape in a field leaves the field. It never stops the agent from there.

const isField = (node: unknown): node is HTMLElement => node instanceof HTMLElement && (node.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(node.tagName))

/** A page without a message box can have another field for letters: Settings has its search. */
const ownField = () => document.querySelector<HTMLElement>('[data-letters]:not([inert] *)')

/** The message box or the page's own field, when a letter can reach it: a page that still loads has none, or keeps it out of sight. */
const boxHere = () => {
  const box = messageBox() ?? ownField()
  return box?.checkVisibility?.() === false ? undefined : (box ?? undefined)
}

// Letters for a page whose box is not there yet. They go into it when it comes, and nowhere else.
const COMES = 5_000
let early = ''
let opened = -Infinity
/** Another page opens, so its box may be on its way. (The first one does when these lines load.) */
export function pageOpens() {
  early = ''
  opened = performance.now()
}
pageOpens()
const comes = () => performance.now() - opened < COMES

/** As typing does, so the box hears of it and the browser's undo knows it. */
function giveEarly(box: EventTarget | null) {
  const held = early
  early = ''
  if (!held || !comes() || box !== document.activeElement) return
  // They were typed after what the box brings along. One that has just come can still have its cursor before that.
  const field = box as HTMLTextAreaElement | HTMLInputElement
  field.setSelectionRange(field.value.length, field.value.length)
  document.execCommand('insertText', false, held)
}

/** A dialog, a menu or a list of choices is open: it has the keys. */
const overlaid = () => !!document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]')

const usable = (node: HTMLElement) => node.isConnected && !node.matches(':disabled') && !node.closest('[inert]')

/** When the place that had the cursor goes away, the cursor goes back to the field before it, or to the message box. */
export function keepCursor(): () => void {
  let fields: HTMLElement[] = []
  let last: HTMLElement | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  const note = ({ target }: Event) => {
    if (!(target instanceof HTMLElement)) return
    last = target
    // Once what draws the page is done, and before the next key.
    if (early && target.matches('[data-composer], [data-letters]')) queueMicrotask(() => giveEarly(target))
    if (isField(target)) fields = [target, ...fields.filter((one) => one !== target && one.isConnected)].slice(0, 4)
  }
  // What is still there once it has lost the focus to nothing was left, so its going away is no business of the cursor.
  const leave = ({ target, relatedTarget }: FocusEvent) => {
    if (relatedTarget) return
    // A removal says it has lost the focus too, while it is still there: look once it is done. Hiding takes it as well.
    queueMicrotask(() => {
      if (last === target && document.activeElement === document.body && usable(target as HTMLElement) && (target as HTMLElement).checkVisibility({ visibilityProperty: true })) last = undefined
    })
  }
  const back = () => {
    timer = undefined
    const now = document.activeElement
    if ((now && now !== document.body && usable(now as HTMLElement)) || overlaid()) return
    ;(fields.find(usable) ?? messageBox())?.focus({ preventScroll: true })
  }
  // Removed or switched off, not left: a press beside a field takes the cursor away on purpose.
  const look = () => {
    // It has just come, and nothing else gives it the cursor.
    if (early) ownField()?.focus({ preventScroll: true })
    if (!last || usable(last) || timer !== undefined) return
    // After a closing dialog has given the focus back, and after a new card has taken it.
    timer = setTimeout(back, 40)
  }
  const watch = new MutationObserver(look)
  watch.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['disabled', 'inert'] })
  document.addEventListener('focusin', note)
  document.addEventListener('focusout', leave)
  return () => {
    clearTimeout(timer)
    watch.disconnect()
    document.removeEventListener('focusin', note)
    document.removeEventListener('focusout', leave)
  }
}

const MOVES = /^(Tab|Arrow\w+|Home|End|Page\w+|F6)$/
/** What a key moved may get the focus a moment after it. */
const MOMENT = 300

/** The ring says where the keyboard is, once the person moves with it. The page itself gives the focus too: to the way
 *  on, to a dialog, back to a button. A ring there looks like a mark that nobody asked for. */
export function ringForKeys(): () => void {
  const { dataset } = document.documentElement
  let moved = -Infinity
  let last: EventTarget | null = null
  const press = ({ key }: KeyboardEvent) => void (moved = MOVES.test(key) ? performance.now() : -Infinity)
  const point = () => void (moved = -Infinity)
  const focus = ({ target }: Event) => {
    // The window came back to the front, with the focus where it was.
    if (target === last) return
    last = target
    if (performance.now() - moved < MOMENT) delete dataset.ring
    else dataset.ring = 'off'
  }
  if (document.activeElement && document.activeElement !== document.body) focus({ target: document.activeElement } as unknown as Event)
  document.addEventListener('keydown', press, true)
  document.addEventListener('pointerdown', point, true)
  document.addEventListener('focusin', focus, true)
  return () => {
    document.removeEventListener('keydown', press, true)
    document.removeEventListener('pointerdown', point, true)
    document.removeEventListener('focusin', focus, true)
    delete dataset.ring
  }
}

/** A letter with no field to go to goes to the message box. The key is not eaten, so the box gets it. */
export function typeHome(event: KeyboardEvent): void {
  if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return
  if (event.key.length !== 1 && !(early && event.key === 'Backspace')) return
  if (event.key === ' ' && !early) return
  if (isField(event.target) || overlaid() || (event.target instanceof Element && event.target.closest('[role="tree"], [role="grid"]'))) return
  const box = boxHere()
  if (box) return box.focus({ preventScroll: true })
  if (!comes()) return
  event.preventDefault()
  early = event.key === 'Backspace' ? early.slice(0, -1) : early + event.key
}

/**
 * Escape in a field: the field is left and keeps its words. True when this press is used up. Only the empty message box
 * lets it through, to stop the agent. A terminal and an editor keep the key for themselves.
 */
export function escapeField({ target }: KeyboardEvent): boolean {
  if (!isField(target)) return false
  if (target.closest('.xterm, .cm-editor')) return true
  if (target.matches('[data-composer]') && !(target as HTMLTextAreaElement).value) return false
  target.blur()
  return true
}
