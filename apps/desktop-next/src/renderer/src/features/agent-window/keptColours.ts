import { scopeKey } from '@/models/account'
import { onRestore } from '@/models/interface'
import { onScopeReset, scopedStore } from '@/models/scope'
import type { Colours } from './preview'

/** An agent's change the person kept, over the one kept before it, and the person's own colours it was kept over
 *  (their catalog form, as JSON): when those change, what an agent changed gives way. */
export interface KeptColours {
  id: string
  change: Colours
  before: KeptColours | null
  over: string
}

// Every open window of the person wears what they kept, and a change in one shows in the others at once. It lasts only
// while the app runs: the windows tell each other over a BroadcastChannel (as models/workbench/detach.ts does), and
// nothing is written to the disk, so a new start of the app wears none. A window that opens asks the others.
// Small, so that each window has it from startup and can tell whether to load what paints it (./register.ts).

interface Word {
  kind: 'ask' | 'kept'
  /** Whose: a window of another person or organization does not listen. */
  scope: string | undefined
  current?: KeptColours | null
  /** When it was kept or taken back; the latest wins. */
  at?: number
}

/** What is kept now, and when. `at` 0: this window has heard of nothing yet. */
export const useKeptColours = scopedStore<{ current: KeptColours | null; at: number }>(() => ({ current: null, at: 0 }))

const channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel('nexus.agent-colours') : undefined
/** While nobody is known here, there is nobody to share with. */
const say = (word: Omit<Word, 'scope'>) => {
  const scope = scopeKey()
  if (scope !== undefined) channel?.postMessage({ ...word, scope } satisfies Word)
}

/** Keeps `current` (null: nothing) in every open window. */
export function putKept(current: KeptColours | null) {
  const at = Math.max(Date.now(), useKeptColours.getState().at + 1)
  useKeptColours.setState({ current, at })
  say({ kind: 'kept', current, at })
}

channel?.addEventListener('message', ({ data }: MessageEvent<Word>) => {
  if (data.scope === undefined || data.scope !== scopeKey()) return
  const now = useKeptColours.getState()
  if (data.kind === 'ask') {
    if (now.at) say({ kind: 'kept', current: now.current, at: now.at })
  } else if (data.kind === 'kept' && typeof data.at === 'number' && data.at > now.at) {
    useKeptColours.setState({ current: data.current ?? null, at: data.at })
  }
})
say({ kind: 'ask' })
// Another person or organization here: theirs, if another window has it.
onScopeReset(() => void say({ kind: 'ask' }))
// "Restore default interface" (in every open window, or in this one alone when main does not answer): nothing kept.
onRestore(() => {
  if (useKeptColours.getState().current) putKept(null)
})
