import { lazy, Suspense } from 'react'
import { editorParts } from '@/features/files'
import { loadAgain } from '@/lib/whenLoaded'
import { Button } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import type { EditProps } from './edit/Edit'
import { Waiting } from './PageFrame'

/** Formats that are text. A whiteboard and a sheet are edited in other ways. */
const TEXT = ['html', 'md', 'jsx']
export const mayEdit = (row: Pick<LibraryRow, 'page' | 'own' | 'edits' | 'revoked' | 'format'>) => row.page && !row.revoked && (row.own || !!row.edits) && TEXT.includes(row.format)

// Not a `part`: those load by themselves when the app is idle, and few people edit a page by hand.
const load = async () => {
  const [{ Edit }, parts] = await Promise.all([import('./edit/Edit'), editorParts()])
  return { default: (props: EditProps) => <Edit {...props} parts={parts} /> }
}
const Edit = lazy(() => loadAgain(load))

export const PageEdit = (props: EditProps) => (
  <Suspense fallback={<Waiting />}>
    <Edit key={props.page} {...props} />
  </Suspense>
)

export const EditButton = ({ onEdit }: { onEdit(): void }) => (
  <Button size="sm" onClick={onEdit}>
    Edit
  </Button>
)
