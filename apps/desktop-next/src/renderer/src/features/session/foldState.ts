import type { Row } from '@/models/sessions'
import { fold } from './folds'
import { scopedStore } from '@/models/scope'

// What the person opened, by session. It lasts while the app runs, so a session comes back as they left it.

interface Opened {
  open: ReadonlySet<string>
  /** The cards that show their earlier steps too. */
  all: ReadonlySet<string>
}
const NONE: Opened = { open: new Set(), all: new Set() }

const useFolds = scopedStore<Record<string, Opened>>(() => ({}))
export const useOpened = (session: string) => useFolds((all) => all[session] ?? NONE)

function change(session: string, part: keyof Opened, keys: readonly string[], on: boolean) {
  useFolds.setState((state) => {
    const was = state[session] ?? NONE
    const next = new Set(was[part])
    for (const key of keys) if (on) next.add(key)
    else next.delete(key)
    return { [session]: { ...was, [part]: next } }
  })
}
export const setFold = (session: string, key: string, on: boolean) => change(session, 'open', [key], on)
export const showEarlier = (session: string, card: string) => change(session, 'all', [card], true)

/** Opens what hides the row `key`, so that find and jumps can show it. */
export function reveal(session: string, rows: readonly Row[], key: string) {
  const everything = { has: () => true } as unknown as ReadonlySet<string>
  const items = fold(rows, everything, everything, false)
  let at = items.findIndex((item) => item.key === key)
  if (at < 0) return
  const above: string[] = []
  for (let depth = items[at]!.depth; depth > 0 && at > 0; ) {
    const item = items[--at]!
    if (item.kind !== 'head' || item.depth >= depth) continue
    depth = item.depth
    above.push(item.key)
  }
  if (!above.length) return
  change(session, 'open', above, true)
  change(session, 'all', above, true)
}
