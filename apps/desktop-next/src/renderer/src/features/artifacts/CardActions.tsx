import { useState } from 'react'
import { Actions, exported, REACH, ShareDialog, useLibrary } from '@/features/library'
import { pageKey } from '@/models/workbench/artifacts'
import { Button } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'

/** Share and the rest of what the Library can do, on the card of a page that the session made. */
export function CardActions({ id, title }: { id: string; title: string }) {
  const { data } = useLibrary()
  const [share, setShare] = useState(false)
  const key = pageKey(id)
  if (!data) return null
  // A page that no list has yet acts as one of the person's own: Gateway still decides.
  const listed = [...data.pages.rows, ...data.withMe.rows, ...data.byMe.rows].find((one) => one.key === key)
  const row: LibraryRow = listed ?? { key, id, own: true, page: true, pageId: id, title, format: 'html', version: 0, by: '', mine: true, outside: false, revoked: false, audience: '', reach: 'you', link: '', viewerUrl: '', updatedAt: '' }
  return (
    <>
      {row.own && (
        // Who can open it now, before anything is pressed.
        <Button size="sm" variant="ghost" icon={listed && REACH[listed.reach]} title={listed && (listed.audience || 'Only you')} onClick={() => setShare(true)}>
          Share
        </Button>
      )}
      <Actions row={row} />
      {share && <ShareDialog page={exported(row)} close={() => setShare(false)} />}
    </>
  )
}
