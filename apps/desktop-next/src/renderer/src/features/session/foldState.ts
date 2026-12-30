import type { Row } from '@/models/sessions'
import { fold, type Opened } from './folds'
import { scopedStore } from '@/models/scope'

// What the person opened and closed, by session. It lasts while the app runs, so a session comes back as they left it.

const NONE: Opened = { open: new Set(), shut: new Set(), all: new Set() }

const useFolds = scopedStore<Record<string, Opened>>(() => ({}))
export const useOpened = (session: string) => useFolds((all) => all[session] ?? NONE)

const put = (of: ReadonlySet<string>, key: string, on: boolean) => {
  const next = new Set(of)
  if (on) next.add(key)
  else next.delete(key)
  return next
}
/** What the person says of a card holds from then on, also when the agent is done with it. */
export const setFold = (session: string, key: string, on: boolean) =>
  useFolds.setState((state) => {
    const was = state[session] ?? NONE
    return { [session]: { ...was, open: put(was.open, key, on), shut: put(was.shut, key, !on) } }
  })
export const showEarlier = (session: string, card: string) =>
  useFolds.setState((state) => {
    const was = state[session] ?? NONE
    return { [session]: { ...was, all: put(was.all, card, true) } }
  })

/** Opens what hides the row `key`, so that find and jumps can show it. */
export function reveal(session: string, rows: readonly Row[], key: string) {
  for (const item of fold(rows, useFolds.getState()[session] ?? NONE, false)) {
    const at = item.kind === 'steps' ? item.rows.findIndex((row) => row.key === key) : -1
    if (at < 0 || item.kind !== 'steps') continue
    if (!item.open) setFold(session, item.key, true)
    if (at < item.from) showEarlier(session, item.key)
    return
  }
}
