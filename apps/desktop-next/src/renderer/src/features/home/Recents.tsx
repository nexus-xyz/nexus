import { useMemo } from 'react'
import { SessionRow } from '@/features/sidebar'
import { listsOf, useSidebar, viewOf } from '@/models/sessions'
import { useSidebarShown } from '@/models/settings'
import { ListHead } from '@/ui'

const SHOWN = 5

/** The sessions to go back to, while the sidebar is closed. The sidebar already has them. */
export function Recents() {
  const closed = !useSidebarShown()
  const work = useSidebar((s) => s.rail.work)
  const rows = useMemo(() => listsOf(work).flatMap(({ rows }) => rows.filter(({ depth }) => depth === 0)).slice(0, SHOWN), [work])
  if (!closed || rows.length === 0) return null
  return (
    <section aria-label="Pick up where you left off" className="animate-arrive mt-8 rounded-lg bg-card p-1.5 shadow-panel in-data-art:bg-cover/85">
      <ListHead>Pick up where you left off</ListHead>
      {rows.map((row) => (
        <SessionRow key={viewOf(row.id)} row={row} />
      ))}
    </section>
  )
}
