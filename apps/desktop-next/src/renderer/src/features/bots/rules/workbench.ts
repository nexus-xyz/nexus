import type { Conversation, Run } from '@shared/rest/bots'
import { sessionOf } from './runs'
import { placeOf } from './turns'

// Which of a bot's sessions the side pane and the terminals look into on its page. Only one that this app reaches: a
// session in its lists, with a machine. A cloud bot's machine is read through Gateway only, so it has none.

/** The sessions of a bot, the likeliest first: its one conversation on this computer, the conversation Gateway names,
 *  then the session of each run from the newest. */
export function candidatesOf(runs: readonly Run[], talk: Conversation | undefined, local: string | undefined): string[] {
  const all = [local, talk?.session, ...runs.map((run) => sessionOf(run) ?? placeOf(run, talk))]
  return [...new Set(all.filter((one): one is string => !!one))]
}

/** The first of them that this app reaches. Undefined: the page has no tools. */
export const workbenchSessionOf = (runs: readonly Run[], talk: Conversation | undefined, local: string | undefined, reaches: (session: string) => boolean) =>
  candidatesOf(runs, talk, local).find(reaches)
