import { AlertTriangle } from 'lucide-react'
import { useEffect, useState } from 'react'
import { EmptyState } from '@/ui'
import { SheetTabs } from '../edit/sheet/Bars'
import { Grid } from '../edit/sheet/grid'
import { Surface } from '../edit/sheet/Surface'
import { Waiting } from '../PageFrame'
import { readTable } from '.'

/** A CSV or Excel file as a sheet, to read and to copy from. */
export function Preview({ name, bytes }: { name: string; bytes: Uint8Array }) {
  const [grid] = useState(() => new Grid(true))
  const [read, setRead] = useState<{ bytes: Uint8Array; notes: string[]; problem?: string }>()
  useEffect(() => {
    let gone = false
    readTable(name, bytes).then(
      ({ sheet, notes }) => {
        if (gone) return
        grid.look(sheet)
        setRead({ bytes, notes })
      },
      (error: Error) => gone || setRead({ bytes, notes: [], problem: error.message }),
    )
    return () => void (gone = true)
  }, [grid, name, bytes])
  if (!read) return <Waiting />
  if (read.problem) return <EmptyState className="h-full" icon={AlertTriangle} title="Couldn't show this file as a table" description={read.problem} />
  return (
    <div className="flex h-full flex-col">
      {read.notes.length > 0 && <p className="shrink-0 border-b border-border px-3 py-1 text-xs text-muted-foreground">{read.notes.join(' ')}</p>}
      <div className="min-h-0 flex-1">
        <Surface grid={grid} />
      </div>
      <SheetTabs grid={grid} />
    </div>
  )
}
