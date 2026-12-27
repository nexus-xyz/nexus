import { Suspense, useEffect } from 'react'
import { part } from '@/models/registry'
import { closeNotes, useLinkNotes } from './notes'

/** Only who followed a link sees it, so it is not in the page's first load. */
const Said = part(() => import('./LinkNotes').then((m) => m.LinkNotes))

export function LinkNotesSlot() {
  const told = useLinkNotes((s) => s.notes !== null)
  useEffect(() => closeNotes, [])
  return (
    told && (
      <Suspense>
        <Said />
      </Suspense>
    )
  )
}
