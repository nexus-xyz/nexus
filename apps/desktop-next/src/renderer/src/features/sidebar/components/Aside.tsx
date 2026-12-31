import { viewOf } from '@/models/sessions'
import type { ReactNode } from 'react'
import { Archive } from 'lucide-react'
import type { SidebarRow } from '@shared/view-models'
import { Checkbox, Chevron, Collapse, Icon, type IconType, Swap } from '@/ui'
import { dropTarget, useDrag, useDropMark } from '../drag'
import { putAway } from '../putAway'
import { toggle as toggleSelect, useSelect } from '../select'
import { DropMark } from './DropMark'
import { useFold } from '../rows'
import { FEW, Rows } from './Rows'
import { SessionRow } from './SessionRow'

/** Sessions out of the way: closed until the person opens the list. A session dropped on the head goes in. */
export function Aside({ id, icon, title, rows, pick }: { id: string; icon: IconType; title: string; rows: readonly SidebarRow[]; pick?: boolean }): ReactNode {
  const [open, toggle] = useFold(id)
  const selecting = useSelect((s) => s.on && !!pick && rows.length > 0)
  const picked = useSelect((s) => rows.filter((row) => s.ids.has(row.id)).length)
  const drop = useDropMark(id)
  const takes = id === 'snoozed' || id === 'done' || id === 'archived' ? id : undefined
  const dragging = useDrag((s) => !!takes && s.kind === 'session')
  // Empty, it shows only while a session is dragged, as somewhere to drop it. Archived is always there.
  if (rows.length === 0 && !dragging && id !== 'archived') return null
  const take = dropTarget(
    id,
    (drag) => (takes && drag.kind === 'session' && !rows.some((row) => row.id === drag.id) ? 'into' : undefined),
    (drag) => putAway(drag.id!, takes!),
  )
  return (
    <div className={id === 'archived' ? undefined : 'mt-2'}>
      <div className="relative flex items-center" {...take}>
        {selecting && <Checkbox checked={picked === rows.length ? true : picked > 0 ? 'indeterminate' : false} onCheckedChange={() => toggleSelect(...rows.map((row) => row.id))} label={`Select all in ${title}`} className="ml-2" />}
        <button type="button" aria-expanded={open} onClick={toggle} className="transition-state flex h-row min-w-0 flex-1 items-center gap-2 rounded-control px-2 text-left text-row text-muted-foreground hover:bg-hover hover:text-foreground active:bg-pressed">
          {!selecting && <Icon icon={icon} size={18} className="-mx-px text-icon" />}
          <span className="flex-1">{title}</span>
          {rows.length > 0 && (
            <>
              <Swap of={rows.length} className="text-xs text-faint tabular-nums">{rows.length}</Swap>
              <Chevron open={open} className="-mr-0.5 -ml-1 text-faint" />
            </>
          )}
        </button>
        <DropMark where={drop} />
      </div>
      <Collapse open={open} room={rows.length > FEW ? 'at-once' : 'moves'}>
        {rows.length === 0 && <div className="flex h-line items-center pl-8 text-sm text-faint">Nothing here yet</div>}
        <Rows rows={rows}>{(row) => <SessionRow key={viewOf(row.id)} row={row} indent pick={pick} aside={(id === 'snoozed' || id === 'done') && row.depth === 0 ? id : undefined} />}</Rows>
      </Collapse>
    </div>
  )
}

/** Put away stays at the foot however far the list scrolls, and its own rows scroll inside it. */
export function Archived({ id = 'archived', rows, pick }: { id?: string; rows: readonly SidebarRow[]; pick?: boolean }) {
  return (
    <div className="scroll-y scroll-edges max-h-60 shrink-0 px-2 pb-2 [--foot:8px]">
      <Aside id={id} icon={Archive} title="Archived" rows={rows} pick={pick} />
    </div>
  )
}
