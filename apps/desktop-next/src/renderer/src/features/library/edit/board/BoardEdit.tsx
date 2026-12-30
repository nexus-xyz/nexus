import { AlertTriangle } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Button, EmptyState } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { Waiting } from '../../PageFrame'
import { Strip } from '../Strip'
import { type How, usePageDraft } from '../usePageDraft'
import { askAbout, askWords } from './ask'
import { Look, Tools, Zoom } from './Bars'
import { asBoard } from './doc'
import { Surface } from './Surface'
import { Whiteboard } from './whiteboard'

/** A board changes in many small steps, so its versions are further apart than those of a text. Readers see each step. */
const HOW: How = { content: asBoard, pause: 15_000 }

export interface BoardEditProps {
  page: string
  /** What Nexus is asked about: the board in the lists, when it is the person's own. */
  row?: LibraryRow
  /** The session that the board is beside. */
  session?: string
  onDone(): void
}

/** Editing a whiteboard by hand. */
export function BoardEdit({ page, row, session, onDone }: BoardEditProps) {
  const { draft, failure, again, leave } = usePageDraft(page, undefined, HOW)
  const [board] = useState(() => new Whiteboard())
  const { doc, awareness } = draft ?? {}
  useEffect(() => {
    if (!doc || !awareness) return
    board.open(doc, awareness)
    return () => board.close()
  }, [board, doc, awareness])
  const ask = async (words: string) => {
    if (!row || !draft) return
    const { shapes, selected } = board.state
    const all = askWords(words, shapes, selected)
    // Nexus reads the saved board. When it could not be saved, the strip says why.
    await draft.save().catch(() => {})
    if (await draft.saved()) askAbout(all, { ...row, version: draft.base }, session)
  }
  return (
    <div className="flex h-full flex-col">
      <Strip draft={draft} leave={leave} onDone={onDone} />
      <div className="min-h-0 flex-1">
        {failure && !draft ? (
          <EmptyState className="h-full" icon={AlertTriangle} title="Couldn't open the page for editing" description={failure} action={<Button onClick={again}>Try again</Button>} />
        ) : draft ? (
          <Surface board={board}>
            <Look board={board} onAsk={row && ((words) => void ask(words))} />
            <Tools board={board} />
            <Zoom board={board} />
          </Surface>
        ) : (
          <Waiting />
        )}
      </div>
    </div>
  )
}
