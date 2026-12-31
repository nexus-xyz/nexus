import { AppWindow, FileText, MessageSquare, Palette, Presentation, Shapes, Table2 } from 'lucide-react'
import { type CSSProperties, memo } from 'react'
import { pageRow, useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { age } from '@/lib/format'
import { useAfterDraw } from '@/lib/useAfterDraw'
import { now } from '@/services/core'
import { Badge, Icon, Tooltip } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { CardActions, WithActions } from './Actions'
import { Cover } from './Cover'
import { kindName, kindOf, pageOf } from './items'
import { type Canvas, noteOpened } from './opened'
import type { Paper } from './previews'
import { REACH } from './reach'
import { useRoom } from './rush'

export const ICONS = { site: AppWindow, doc: FileText, sheet: Table2, board: Shapes, chat: MessageSquare, slides: Presentation, design: Palette }
const iconOf = (row: LibraryRow, canvas?: Canvas) => ICONS[kindOf(row) === 'site' && canvas ? canvas : kindOf(row)]

/** Another organization's share opens in the browser, and a revoked link opens nothing. */
function useOpen(row: LibraryRow, onOpen: (row: LibraryRow) => void) {
  const web = useWeb()
  return () => {
    if (row.revoked) return
    if (!row.outside || row.mine) return onOpen(row)
    noteOpened(pageOf(row))
    web.openUrl(new URL(row.viewerUrl || `/a/${encodeURIComponent(row.id)}`, web.url('/')).href)
  }
}

export interface Placed {
  row: LibraryRow
  /** What it turned out to be when it was open here. */
  canvas?: Canvas
  /** What its picture is made for. */
  paper: Paper
  /** "Opened 3h ago". */
  when: string
  /** Everything beside it has the same mark, so it says nothing. */
  unmarked?: boolean
  index: number
  style: CSSProperties
  onOpen(row: LibraryRow): void
}

/** Who can open it. */
const Mark = ({ row }: { row: LibraryRow }) => (
  <Tooltip label={row.audience}>
    <span role="img" aria-label={row.audience} className="flex size-5 items-center justify-center text-icon">
      <Icon icon={REACH[row.reach]} size={13} />
    </span>
  </Tooltip>
)

/**
 * An artifact in the gallery. It comes as its ground and its name, and the rest when there is time: a card that a fast
 * scroll passes on a busy computer never has more. On a quiet one the rest is there in the next frame.
 */
export const Card = memo(function Card({ row, canvas, when, unmarked, index, style, onOpen, paper }: Placed) {
  const open = useOpen(row, onOpen)
  const [after, room] = [useAfterDraw(), useRoom()]
  const rest = after && room
  return (
    <li data-index={index} style={style} className="group absolute top-0 left-0 flex flex-col">
      <div className="transition-state min-h-0 flex-1 rounded-md bg-well ring-1 ring-ring-panel group-hover:ring-ring-control-hover" data-cover={rest ? undefined : 'waits'}>
        {rest && <Cover row={row} canvas={canvas} paper={paper} />}
      </div>
      <div className="flex h-14 shrink-0 items-start gap-1 pt-2.5 pl-0.5">
        <div className="min-w-0 flex-1">
          {/* The whole card opens it. The mark and the ⋯ stand over that. */}
          <button type="button" data-open="" aria-disabled={row.revoked || undefined} onClick={open} title={row.by && row.by !== 'You' ? `${row.title} · ${row.by}` : row.title} dir="auto" className="block w-full truncate text-left text-sm font-medium text-foreground outline-none after:absolute after:inset-0 after:rounded-md focus-visible:after:ring-2 focus-visible:after:ring-focus aria-disabled:text-muted-foreground">
            {row.title}
          </button>
          {rest && (
            <p className="flex text-xs text-faint">
              <span className="shrink-0">{kindName(row, canvas)}</span>
              {row.by !== 'You' && row.by && <span className="min-w-0 truncate whitespace-pre"> · {row.by}</span>}
              {when && <span className="shrink-0 whitespace-pre"> · {when}</span>}
            </p>
          )}
        </div>
        {rest && (
          <span className="relative flex shrink-0 items-center gap-0.5">
            {row.revoked && <Badge>Link turned off</Badge>}
            <span className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 has-data-[state=open]:opacity-100 [@media(hover:none)]:opacity-100">{!row.revoked && <CardActions row={row} />}</span>
            {!unmarked && !row.revoked && row.reach !== 'you' && <Mark row={row} />}
          </span>
        )}
      </div>
    </li>
  )
})

/** A line of a list. `marked`: it is the one the person comes back from. */
export const Item = ({ row, onOpen, marked }: { row: LibraryRow; onOpen(row: LibraryRow): void; marked?: boolean }) => (
  <WithActions row={row}>
    {(more) => (
      <li className={cn(pageRow, 'relative', marked && 'bg-selected')}>
        <Words row={row} onOpen={onOpen} says={[kindName(row), row.version ? `v${row.version}` : '', row.by, row.audience]} when={row.updatedAt && age(Date.parse(row.updatedAt), now())} narrow />
        {more ? <span className="relative flex">{more}</span> : <span className="w-6" />}
      </li>
    )}
  </WithActions>
)
/** The same on the page, in its place. */
export const Line = memo(function Line({ row, canvas, when, unmarked, index, style, onOpen }: Placed) {
  return (
    <li data-index={index} style={style} className={cn(pageRow, 'absolute top-0 left-0')}>
      <Words row={row} canvas={canvas} onOpen={onOpen} says={[kindName(row, canvas), row.by === 'You' ? '' : row.by, unmarked ? '' : row.audience]} when={when} />
      {row.revoked ? <span className="w-6" /> : <span className="relative flex"><CardActions row={row} /></span>}
    </li>
  )
})
function Words({ row, canvas, onOpen, says, when, narrow }: { row: LibraryRow; canvas?: Canvas; onOpen(row: LibraryRow): void; says: string[]; when: string; narrow?: boolean }) {
  const open = useOpen(row, onOpen)
  const details = says.filter(Boolean).join(' · ')
  return (
    <>
      <Icon icon={iconOf(row, canvas)} className="text-icon" />
      <button type="button" data-open="" aria-disabled={row.revoked || undefined} onClick={open} title={row.title} className="min-w-0 flex-1 py-1.5 text-left after:absolute after:inset-0 after:rounded-control aria-disabled:opacity-50">
        <span dir="auto" className="block truncate text-left text-sm font-medium text-foreground">
          {row.title}
        </span>
        <span className="relative z-1 block truncate text-xs text-faint" title={details}>
          {details}
        </span>
      </button>
      {row.revoked && <Badge>Link turned off</Badge>}
      <time dateTime={row.updatedAt || undefined} className={cn('shrink-0 text-right text-xs tabular-nums text-faint', narrow ? 'w-10' : 'w-28 phone:w-auto')}>
        {when}
      </time>
    </>
  )
}
