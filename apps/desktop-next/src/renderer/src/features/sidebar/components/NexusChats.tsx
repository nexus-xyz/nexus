import { useSidebar, viewOf } from '@/models/sessions'
import { Collapse } from '@/ui'
import { FEW, Rows, ShowMore } from './Rows'
import { SessionRow } from './SessionRow'

/** The sessions with Nexus, under its row, as a project's are under its name. */
export function NexusChats() {
  const list = useSidebar((s) => s.rail.work.apart)
  const searching = useSidebar((s) => s.query.trim() !== '')
  if (!list) return null
  const { key, folded, rows, hidden, cut } = list
  return (
    <Collapse open={!folded} room={rows.length > FEW ? 'at-once' : 'moves'}>
      <Rows rows={rows} still={searching}>{(row) => <SessionRow key={viewOf(row.id)} row={row} plain group={searching ? undefined : key} pick />}</Rows>
      <ShowMore group={key} hidden={hidden} cut={cut} />
    </Collapse>
  )
}
