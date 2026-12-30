import { AlertTriangle } from 'lucide-react'
import { useEffect, useState, useSyncExternalStore } from 'react'
import { Button, EmptyState } from '@/ui'
import { Waiting } from '../../PageFrame'
import { Strip } from '../Strip'
import { type How, usePageDraft } from '../usePageDraft'
import { SheetTabs, Tools } from './Bars'
import { asSheet } from './doc'
import { Grid } from './grid'
import { Surface } from './Surface'

const HOW: How = { content: asSheet, pause: 5_000 }

/** Editing a sheet by hand. */
export function SheetEdit({ page, onDone }: { page: string; onDone(): void }) {
  const { draft, failure, again, leave } = usePageDraft(page, undefined, HOW)
  const [grid] = useState(() => new Grid())
  const { note } = useSyncExternalStore(grid.subscribe, () => grid.state)
  const { doc, awareness } = draft ?? {}
  useEffect(() => {
    if (!doc || !awareness) return
    grid.open(doc, awareness)
    return () => grid.close()
  }, [grid, doc, awareness])
  return (
    <div className="flex h-full flex-col">
      {/* What is still being typed is a part of the sheet, too. */}
      <Strip draft={draft} note={note} leave={async () => (grid.leave(), leave())} onDone={onDone} />
      {failure && !draft ? (
        <EmptyState className="flex-1" icon={AlertTriangle} title="Couldn't open the page for editing" description={failure} action={<Button onClick={again}>Try again</Button>} />
      ) : draft ? (
        <>
          <Tools grid={grid} />
          <div className="min-h-0 flex-1">
            <Surface grid={grid} onSave={() => (grid.leave(), void draft.save().catch(() => {}))} />
          </div>
          <SheetTabs grid={grid} />
        </>
      ) : (
        <Waiting />
      )}
    </div>
  )
}
