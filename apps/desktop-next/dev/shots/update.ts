import type { Shots } from './shots'

/** A new version waits for what still works on this computer (features/local-banner). */
const waits = (update: string, words: RegExp, more: Partial<Shots[string]> = {}): Shots[string] => ({ search: `&update=${update}`, ...more, run: (page) => page.getByText(words).first().waitFor() })
export default {
  turn: waits('turn', /Nexus updates when “Fix the login redirect” is done/),
  terminals: waits('terminals', /Nexus updates when your terminals are closed/, { size: [900, 640] }),
  elsewhere: waits('elsewhere', /A terminal may still be open in another organization/),
  old: waits('old', /Nexus updates when 2 sessions are done\. “Plan the next release” needs your answer/),
  // Not a version that waits, but said in the same place: the store of sign-ins and keys does not open.
  store: waits('store', /Start fresh\? You'll need to enter/),
} satisfies Shots
