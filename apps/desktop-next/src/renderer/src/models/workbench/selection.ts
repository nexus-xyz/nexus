import { type Excerpt, withExcerpt } from '@/lib/excerpt'
import { readDraft, writeDraft } from '../drafts'
import { focusComposer, ideSizes, isIde, leaveIde, setIdeSizes } from '../ide'
import { notify } from '../notices'
import { isPhone } from '../settings'
import { isProjectPlace } from './place'

// What is selected in the editor and the terminals, for "Add to the session".

export interface Source {
  place: string
  /** Code goes before what a terminal printed. */
  kind: 'code' | 'terminal'
  focused(): boolean
  read(): Excerpt | undefined
}
const sources = new Set<Source>()
export function offerSelection(source: Source): () => void {
  sources.add(source)
  return () => void sources.delete(source)
}

/** The selection with the cursor in it, else the code's, else a terminal's. */
export function selected(place: string): Excerpt | undefined {
  const rank = (one: Source) => (one.focused() ? 0 : one.kind === 'code' ? 1 : 2)
  const here = [...sources].filter((one) => one.place === place).sort((a, b) => rank(a) - rank(b))
  for (const one of here) {
    const found = one.read()
    if (found?.text.trim()) return found
  }
  return undefined
}

/** Puts the selected lines in the message box, which takes the cursor. */
export function addSelection(place: string) {
  const found = selected(place)
  if (!found) return void notify('Select text to add to the session.')
  if (isIde(place) && isPhone()) leaveIde(place)
  else if (isIde(place) && !ideSizes().session) setIdeSizes({ session: true })
  const draft = isProjectPlace(place) ? 'home' : place
  writeDraft(draft, withExcerpt(readDraft(draft), found))
  focusComposer()
}
