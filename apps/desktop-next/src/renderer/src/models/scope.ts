import { create, type StoreApi, type UseBoundStore } from 'zustand'
import { queryClient } from '@/services/query'

// State that belongs to one signed-in person in one organization ("scoped" state). A switch or a sign-out makes every
// scoped store from its initializer again and clears the query cache, in one step. Nothing is reset field by field,
// so a new field can't be forgotten (the GPUI `leave_org` bug class).

/** `first`: see `resetScope`. `moved`: the same person went to another organization of theirs. */
type Reset = (first: boolean, moved: boolean) => void
const resets = new Set<Reset>()

/** Grows with every reset. The shell keys the signed-in tree by it, so component state of the old scope goes too. */
export const useScopeEpoch = create<number>(() => 0)

/** A store that is made from `init` again on every scope reset. `early`: what is in it before the person is known stays. */
export function scopedStore<T>(init: () => T, { early = false } = {}): UseBoundStore<StoreApi<T>> {
  const store = create<T>(init)
  resets.add((first) => !(first && early) && store.setState(init(), true))
  return store
}

/** Cleanup for scoped data that is not in a store: a map of live objects, a timer. */
export const onScopeReset = (reset: Reset) => void resets.add(reset)

/** A store of the device itself: what it holds is true whoever is signed in, such as the look or the pointer. Lint
 *  refuses zustand's own `create` in models and features, so that each store says which of the two it is. */
export const deviceStore = <T>(init: () => T) => create<T>(init)

let person = 0
/** What is drawn for one person. It changes for another one, and not when the app learns whose the window is. */
export const usePerson = create<number>(() => 0)
/** Take it before something that lasts, and ask it after: false once somebody else is signed in, or another organization
 *  is open. What began for one of them is then neither shown nor kept for the other. */
export function samePerson(): () => boolean {
  const then = person
  return () => then === person
}

/** `first`: the app only learned now who the person is. What they opened meanwhile is theirs. `moved`: it is the same
 *  person, in another organization. */
let lastMoved = false
/** The last reset was the same person going to another organization of theirs: the shell around the views stays. */
export const lastWasMove = () => lastMoved

export function resetScope(first = false, moved = false) {
  lastMoved = moved
  if (!first) usePerson.setState(++person, true)
  for (const reset of resets) reset(first, moved)
  // What is on the screen stays there at the first one, and asks again. Before, nobody could get an answer.
  if (first) {
    queryClient.removeQueries({ type: 'inactive' })
    void queryClient.resetQueries()
  } else queryClient.clear()
  useScopeEpoch.setState((epoch) => epoch + 1, true)
}
