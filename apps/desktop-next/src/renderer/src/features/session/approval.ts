// When an answer to a permission counts. A card can come up under a press that was meant for something else, so a key
// allows only after a moment, and only once the whole request was in view.

export { AIMING, ARMING, mayAllow, mayClick } from '@/ui/aim'

/** Somebody who typed this short ago is still typing: the focus stays where it is. */
export const TYPING = 1500

export interface Shown {
  session: string
  request: string
  /** A plan is approved with the same shortcut. */
  kind: 'permission' | 'plan'
  /** When the card came up, or when the last of its text came into view. */
  since: number
  /** All of its text was in view. */
  whole: boolean
  element: HTMLElement
  allow(): void
}

let typed = -Infinity
if (typeof window !== 'undefined') window.addEventListener('input', () => (typed = performance.now()), true)
export const typing = (at = performance.now()) => at - typed < TYPING

const cards = new Map<string, Shown>()
/** A card is on screen. Answers what takes it away. */
export function show(card: Shown) {
  cards.set(card.request, card)
  return () => void (cards.get(card.request) === card && cards.delete(card.request))
}

/** Where a card and its composer are together. One in a row of the transcript has all of its session around it. */
const placeOf = ({ element }: Shown) => (element.closest('[data-prompts]') ?? element.closest('[data-list]'))?.parentElement

/** The card a shortcut is for: the one beside the focus, else the open session's. */
export function cardFor(session: string | undefined, focus: Element | null = document.activeElement): Shown | undefined {
  const all = [...cards.values()]
  return all.find((card) => focus && placeOf(card)?.contains(focus)) ?? all.find((card) => card.session === session)
}

const FIELD = 'input, textarea, select, [contenteditable="true"]'

/** Whether Mod+Enter on `target` is an answer to `card`, and not a press in another field, a dialog or a reason. */
export function meantFor(card: Shown, target: EventTarget | null): boolean {
  if (!(target instanceof Element) || target === document.body) return true
  if (target.closest('[role=dialog], [role=menu], [role=alertdialog]')) return false
  if (!target.closest(FIELD)) return true
  return !card.element.contains(target) && !!placeOf(card)?.contains(target) && !typing()
}
