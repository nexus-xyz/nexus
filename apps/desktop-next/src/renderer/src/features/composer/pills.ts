// The mentions in the message box, as pills. The box holds what the person reads: `@Fix the login` for a session,
// `@login.ts` for a file. Each pill keeps beside the text where it is and what the message says in its place
// (`[Fix the login](session:cs_1)`, `@src/auth/login.ts`), as the mentions of a channel do (channels/mentions.ts).
// Positions are UTF-16 offsets, as a textarea's are.

import { baseName, type Mention, mentionTokens } from '@/lib/mentionTokens'

// The sessions that "@" offers load with the pills (sources.ts).
export { sessionSuggestions, watchDirectory } from './sessionMatch'

export interface Pill {
  /** Where its words start in the box. */
  at: number
  /** Its words in the box: "@" and a name. */
  shown: string
  /** Its words in the message. */
  raw: string
  mention: Mention
}

export const endOf = (pill: Pill) => pill.at + pill.shown.length

/** What the box shows for a mention. The "@" is where the pill draws its mark. */
export const shownOf = (mention: Mention) => `@${mention.kind === 'session' ? mention.title : baseName(mention.path)}`

/** The box's words and pills for a message. */
export function pillsOf(raw: string): { shown: string; pills: Pill[] } {
  let shown = ''
  const pills: Pill[] = []
  for (const token of mentionTokens(raw)) {
    if (token.kind === 'text') {
      shown += token.text
      continue
    }
    const words = shownOf(token)
    pills.push({ at: shown.length, shown: words, raw: token.text, mention: token })
    shown += words
  }
  return { shown, pills }
}

/** The message for the box's words: each pill's words put back as the message says them. */
export function rawOf(shown: string, pills: readonly Pill[]): string {
  let raw = shown
  for (const pill of [...pills].sort((a, b) => b.at - a.at)) if (shown.slice(pill.at, endOf(pill)) === pill.shown) raw = raw.slice(0, pill.at) + pill.raw + raw.slice(endOf(pill))
  return raw
}

/** The pills that an edit spared, moved with the text. An edit inside a pill makes its words plain text. */
export function kept(before: string, after: string, pills: readonly Pill[]): Pill[] {
  if (!pills.length) return []
  let prefix = 0
  let suffix = 0
  const shortest = Math.min(before.length, after.length)
  while (prefix < shortest && before[prefix] === after[prefix]) prefix++
  while (prefix + suffix < shortest && before[before.length - suffix - 1] === after[after.length - suffix - 1]) suffix++
  return pills.flatMap((pill) => {
    if (before.slice(pill.at, endOf(pill)) !== pill.shown) return []
    if (endOf(pill) <= prefix) return [pill]
    if (pill.at >= before.length - suffix) return [{ ...pill, at: pill.at + after.length - before.length }]
    return []
  })
}

/** Undo brings a pill's words back where they were: the pill comes back with them. */
export const restored = (after: string, gone: readonly Pill[]) => gone.filter((pill) => after.slice(pill.at, endOf(pill)) === pill.shown)

/** The pill that `at` is strictly inside of. */
export const pillAt = (pills: readonly Pill[], at: number) => pills.find((pill) => at > pill.at && at < endOf(pill))

/** Where the caret goes with one step: over a pill whole. */
export function stepped(pills: readonly Pill[], caret: number, forward: boolean): number {
  const next = caret + (forward ? 1 : -1)
  const over = pillAt(pills, next)
  return over ? (forward ? endOf(over) : over.at) : next
}

/** A selection that cuts into a pill takes all of it, or, when its end moved back into one, lets go of it. A caret
 *  inside one goes to its nearer end. `before`: the selection until now. */
export function snapped(pills: readonly Pill[], start: number, end: number, before?: readonly [number, number]): [number, number] {
  if (start === end) {
    const inside = pillAt(pills, start)
    if (!inside) return [start, end]
    const to = start - inside.at <= endOf(inside) - start ? inside.at : endOf(inside)
    return [to, to]
  }
  const first = pillAt(pills, start)
  const last = pillAt(pills, end)
  const from = !first ? start : before && start > before[0] ? endOf(first) : first.at
  const to = !last ? end : before && end < before[1] ? last.at : endOf(last)
  return from <= to ? [from, to] : [to, to]
}

/** The pill that one Backspace (`back`) or Delete at the caret takes away whole. */
export const takenAt = (pills: readonly Pill[], caret: number, back: boolean) => pills.find((pill) => (back ? endOf(pill) === caret : pill.at === caret))

/** What a copy of the box's words from `start` to `end` gives: whole pills as the message says them. */
export function rawBetween(shown: string, pills: readonly Pill[], start: number, end: number): string {
  const [from, to] = snapped(pills, start, end)
  const inside = pills.filter((pill) => pill.at >= from && endOf(pill) <= to).map((pill) => ({ ...pill, at: pill.at - from }))
  return rawOf(shown.slice(from, to), inside)
}

/** The pill that a picked suggestion makes, at `at` in the box. Undefined for words that are no mention. */
export function pillFor(insert: string, at: number): Pill | undefined {
  const [token, ...more] = mentionTokens(insert)
  if (!token || token.kind === 'text' || more.length) return undefined
  return { at, shown: shownOf(token), raw: insert, mention: token }
}

export const byPlace = (pills: Pill[]) => pills.sort((a, b) => a.at - b.at)

// What the box does with its pills, at its keys and its clipboard. This file loads with the first mention: most
// messages have none (`import()` in Composer.tsx).

/** The box's words and its pills. */
export interface Pills {
  shown: string
  pills: readonly Pill[]
}

/** By box: the pills that its last edit took, which undo brings back, and those of words that are being pasted. */
const held = new WeakMap<HTMLTextAreaElement, { gone: Pill[]; pasted?: { at: number; pills: Pill[] } }>()
const heldBy = (box: HTMLTextAreaElement) => held.get(box) ?? held.set(box, { gone: [] }).get(box)!

/** The pills after an edit made the box say `shown`. Keeps what it took and lets go of the paste. */
export function edited(box: HTMLTextAreaElement, now: Pills, shown: string): Pill[] {
  const state = heldBy(box)
  const spared = kept(now.shown, shown, now.pills)
  const back = restored(shown, state.gone).filter((pill) => !spared.some((one) => one.at < endOf(pill) && endOf(one) > pill.at))
  const paste = state.pasted
  state.pasted = undefined
  const added = paste ? paste.pills.map((pill) => ({ ...pill, at: pill.at + paste.at })).filter((pill) => shown.slice(pill.at, endOf(pill)) === pill.shown) : []
  state.gone = now.pills.filter((pill) => !spared.includes(pill))
  return byPlace([...spared, ...back, ...added])
}

/** The pills after a pick made the box say `shown`: those it spared, and `pill`, the one picked. */
export function picked(box: HTMLTextAreaElement, now: Pills, shown: string, pill?: Pill): Pill[] {
  heldBy(box).gone = []
  return byPlace([...kept(now.shown, shown, now.pills), ...(pill ? [pill] : [])])
}

/** A pill is one thing: the caret steps over it, and one Backspace or Delete takes it whole, as the browser's own edit,
 *  so that undo brings it back. True when the key did that. */
export function pressed(e: KeyboardEvent, input: HTMLTextAreaElement, pills: readonly Pill[]): boolean {
  const [start, end] = [input.selectionStart, input.selectionEnd]
  if (!pills.length || start !== end || e.shiftKey || e.altKey || e.metaKey || e.ctrlKey) return false
  if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
    const to = stepped(pills, start, e.key === 'ArrowRight')
    if (Math.abs(to - start) <= 1) return false
    e.preventDefault()
    input.setSelectionRange(to, to)
    return true
  }
  const whole = (e.key === 'Backspace' || e.key === 'Delete') && takenAt(pills, start, e.key === 'Backspace')
  if (!whole) return false
  e.preventDefault()
  input.setSelectionRange(whole.at, endOf(whole))
  document.execCommand('delete')
  return true
}

/** Mentions copied from a box or a message come in as pills: their names go in as typing does, and the pills after. */
export function pasteMentions(e: ClipboardEvent, input: HTMLTextAreaElement) {
  const { shown, pills } = pillsOf(e.clipboardData?.getData('text/plain') ?? '')
  if (!pills.length) return
  e.preventDefault()
  const state = heldBy(input)
  state.pasted = { at: Math.min(input.selectionStart, input.selectionEnd), pills }
  if (!document.execCommand('insertText', false, shown)) state.pasted = undefined
}

/** A copy gives the message's own words for its pills, so that pasted elsewhere they still name what they named. */
export function copied(e: ClipboardEvent, input: HTMLTextAreaElement, { shown, pills }: Pills, cut: boolean) {
  const { selectionStart: start, selectionEnd: end } = input
  if (start === end || !pills.some((pill) => pill.at < end && endOf(pill) > start)) return
  e.preventDefault()
  e.clipboardData?.setData('text/plain', rawBetween(shown, pills, start, end))
  if (cut) document.execCommand('delete')
}
