import { addToDraft } from './drafts'
import { kept } from './kept'
import { onScopeReset } from './scope'

// What the person types over a message of theirs, sent or waiting, until it is saved. The field it is typed in goes
// with the window. The words do not: after a quit, a reload or a switch and back they are in the session's message box.

const edits = kept<{ session: string; text: string; window: string }>('edit', { words: true, session: (_, { session }) => session })
export const keepEdit = (id: string, session: string, text: string) => edits.put(id, text.trim() ? { session, text, window: here } : undefined)
export const dropEdit = (id: string) => void (edits.getState()[id] && edits.put(id, undefined))

// Another window may be typing in one now. A window holds a lock with its name for as long as it lives.
const NAME = 'nexus-window '
const here = NAME + Math.random().toString(36).slice(2)
const locks = typeof navigator === 'undefined' ? undefined : (navigator.locks as LockManager | undefined)
void locks?.request(here, () => new Promise(() => {})).catch(() => {})

let round = 0
function recover() {
  const mine = ++round
  // What this window typed for this person before they went is as much without a field.
  const left = Object.entries(edits.getState())
  if (left.length === 0) return
  void Promise.resolve(locks?.query()).catch(() => undefined).then((all) => {
    if (mine !== round) return
    const alive = new Set(all?.held?.map(({ name }) => name))
    for (const [id, one] of left) {
      if (!one || edits.getState()[id] !== one || (one.window !== here && alive.has(one.window))) continue
      addToDraft(one.session, one.text)
      edits.put(id, undefined)
    }
  })
}
onScopeReset(recover)
// These lines may load once the person is known already.
recover()
