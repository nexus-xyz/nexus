import { useAccount } from '../account'
import { onScopeReset } from '../scope'
import { readFirst } from './live'

// The session that the address of a page names is read on a page that just loaded, beside the lists. What else a person
// is likely to open is read later (./readLikely.ts), which the first load does not carry.

/** Nothing is asked for while nobody is signed in: the address of a session can outlive the sign-in. */
export const signedIn = () => useAccount.getState().auth.status === 'signed-in'

export function startReadingFirst(shown: () => string | undefined) {
  // `first`: the page just loaded, and only now learned who the person is.
  onScopeReset((first) => {
    const session = shown()
    if (first && session && signedIn()) readFirst(session)
  })
}
