import { kept } from '@/models/kept'

/** How many rows the group had under its head, for one person in one organization. */
export const useRows = kept<number>('bots-rows')
const AT = 'n'
export const keepRows = (rows: number | undefined) => useRows.getState()[AT] !== rows && useRows.put(AT, rows)
/** Before it was ever read it is one row: "Make a bot". */
export const useHeldRows = () => useRows((s) => s[AT])

/** The empty rows that stand for the bots until they are here, so nothing below moves under the pointer. */
export const HeldRows = ({ rows = 1 }: { rows?: number }) => Array.from({ length: rows }, (_, at) => <div key={at} aria-hidden className="h-row" />)

/** The whole group before its part is here: its name, and the place of its rows. */
export function Held({ folded, rows }: { folded: boolean; rows?: number }) {
  return (
    <div className="mt-1">
      <div className="flex h-row items-center pl-2 text-row font-medium text-foreground">Bots</div>
      {!folded && <HeldRows rows={rows} />}
    </div>
  )
}
