import { lazy, Suspense } from 'react'
import { editorParts } from '@/features/files'
import { loadAgain } from '@/lib/whenLoaded'
import { Button } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import type { BoardEditProps } from './edit/board/BoardEdit'
import type { CanvasEditProps } from './edit/CanvasEdit'
import type { EditProps } from './edit/Edit'
import { Waiting } from './PageFrame'

/** What a person can edit by hand: text, and a whiteboard. */
const EDITED = ['html', 'md', 'jsx', 'board']
export const mayEdit = (row: Pick<LibraryRow, 'page' | 'own' | 'edits' | 'revoked' | 'format'>) => row.page && !row.revoked && (row.own || !!row.edits) && EDITED.includes(row.format)

// Not a `part`: those load by themselves when the app is idle, and few people edit a page by hand.
const load = async () => {
  const [{ Edit }, parts] = await Promise.all([import('./edit/Edit'), editorParts()])
  return { default: (props: EditProps) => <Edit {...props} parts={parts} /> }
}
const Edit = lazy(() => loadAgain(load))
const loadCanvas = async () => {
  const [{ CanvasEdit }, parts] = await Promise.all([import('./edit/CanvasEdit'), editorParts()])
  return { default: (props: CanvasEditProps) => <CanvasEdit {...props} parts={parts} /> }
}
const Canvas = lazy(() => loadAgain(loadCanvas))

const Board = lazy(() => loadAgain(async () => ({ default: (await import('./edit/board/BoardEdit')).BoardEdit })))

export const PageEdit = ({ row, session, ...props }: EditProps & Omit<BoardEditProps, 'page' | 'onDone'>) => (
  <Suspense fallback={<Waiting />}>{props.format === 'board' ? <Board key={props.page} page={props.page} row={row} session={session} onDone={props.onDone} /> : <Edit key={props.page} {...props} />}</Suspense>
)

/** The strip over a design or a deck that is edited where it is. */
export const CanvasStrip = (props: CanvasEditProps) => (
  <Suspense fallback={<div className="h-10 phone:h-12 shrink-0 border-b border-border" />}>
    <Canvas key={props.page} {...props} />
  </Suspense>
)

export const EditButton = ({ onEdit }: { onEdit(): void }) => (
  <Button size="sm" onClick={onEdit}>
    Edit
  </Button>
)
