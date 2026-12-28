import { type ReactNode, useState } from 'react'
import { loadPart, part } from '@/models/registry'
import { type IconType, Popover, PopoverContent, PopoverTrigger } from '@/ui'

const Panel = part(() => import('./SearchPanel').then((m) => m.Panel))

export interface SearchRow {
  key: string
  name: string
  hint?: string
  icon?: IconType
  /** Another mark in the icon's place. */
  mark?: ReactNode
  /** The heading over it and those that follow, while nothing is searched. */
  group?: string
  /** Only a search finds it. */
  hidden?: boolean
  /** Only there while nothing is searched, and a press leaves the list open. */
  more?: boolean
  checked?: boolean
  /** It stays below the list, whatever is searched. */
  always?: boolean
  run(): void
}

export interface Props {
  chip: ReactNode
  /** What is searched, such as "Search projects". */
  label: string
  /** With nothing to choose from. */
  empty: string
  /** `“{search}”` found nothing. */
  none(search: string): string
  rows: readonly SearchRow[]
  /** What still comes, or did not, under the list. */
  note?: ReactNode
  /** More rows are on their way. */
  waits?: boolean
  onOpen?(): void
}

/** A long list under a chip, with its search. Arrows move, Enter picks, Escape empties the search and then closes. */
export function SearchMenu(props: Props) {
  const [open, setOpen] = useState(false)
  return (
    <Popover open={open} onOpenChange={(next) => {
      if (!next) return setOpen(false)
      props.onOpen?.()
      void loadPart(Panel).then(() => setOpen(true))
    }}>
      <PopoverTrigger asChild>{props.chip}</PopoverTrigger>
      <PopoverContent className="flex max-h-[min(560px,var(--radix-popover-content-available-height))] w-80 flex-col overflow-hidden p-0">
        <Panel {...props} onClose={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}
