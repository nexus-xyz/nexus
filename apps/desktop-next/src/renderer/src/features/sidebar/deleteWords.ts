import type { Asked } from '@/models/sessions'
import type { Work } from '@/models/unpushed'

// What the question before a delete says. `stays`: the server did not say that it deletes everything, so a copy of the
// history stays, and no word may promise that the machine and its files go: only what the person loses is said.
// No row says whether others can see a session, so nothing here says "for everyone".

type Lost = Exclude<Work, 'pushed'>
const WHY: Record<Lost | Asked, string> = {
  uncommitted: "It has changes that aren't committed.",
  unpushed: "It has commits that aren't on GitHub.",
  unknown: "Couldn't tell whether it has work that isn't on GitHub.",
  unchecked: "Couldn't check for work that isn't on GitHub.",
  asleep: "Couldn't check for work that isn't on GitHub, because the machine isn't running.",
  silent: "Couldn't check for work that isn't on GitHub, because the machine didn't answer.",
  // The server asks the person, and does not say why.
  asked: "It may have work that isn't on GitHub.",
}

/** One cloud session. Its name is in the title. */
export function wordsOfOne(lost: Lost | Asked | undefined, stays: boolean): string {
  const copy = 'A copy of its history stays on the server.'
  if (lost) return `${WHY[lost]} If you delete this session, ${stays ? `you can't get that work back. ${copy}` : 'its machine and everything on it are deleted too.'}`
  return `${stays ? copy : 'Its history, its machine and everything on it are deleted too.'} Its branch and pull request stay on GitHub.`
}

/** Several, of any kind. `all`: those that are deleted. `copies`: of how many of them the history stays on the server.
 *  `kept`: how many can't be deleted. */
export function wordsOfMany({ all, lost, copies, stays, kept = 0 }: { all: number; lost: readonly Lost[]; copies: number; stays: boolean; kept?: number }): string {
  const stay = kept > 0 && `${kept} of them can't be deleted yet, so ${kept === 1 ? 'it stays' : 'they stay'}.`
  if (all === 0) return `${kept === 1 ? 'It' : 'They'} can't be deleted yet.`
  const work = lost.length > 0 && `${lost.length} of them ${lost.some((one) => one !== 'unpushed' && one !== 'uncommitted') ? 'may have' : lost.length === 1 ? 'has' : 'have'} work that isn't on GitHub, and ${stays ? "you can't get it back" : 'it is deleted too'}.`
  const history = copies === 0 ? [kept ? 'The history of the others is deleted.' : `${all === 1 ? 'Its' : 'Their'} history is deleted.`] : copies === all && !kept ? [`A copy of ${all === 1 ? 'its' : 'their'} history stays on the server.`] : [`A copy of the history of ${copies} of them stays on the server.`, ...(kept ? [] : ['The history of the others is deleted.'])]
  return (stays ? [work, ...history, stay] : [stay, ...history, work]).filter(Boolean).join(' ')
}

/** Those that stayed, because the server or the engine asks about each one's work first. */
export function wordsOfStayed(titles: readonly string[]): [title: string, description: string] {
  if (titles.length === 1) return [`“${titles[0]}” wasn't deleted`, "It may have work that isn't on GitHub. To delete it anyway, choose Delete in its menu."]
  const names = titles.map((title) => `“${title}”`)
  return [`${titles.length} sessions weren't deleted`, `${names.slice(0, -1).join(', ')} and ${names.at(-1)} may have work that isn't on GitHub. To delete one anyway, choose Delete in its menu.`]
}
