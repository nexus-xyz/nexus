import { useLayoutEffect, useRef, useState } from 'react'
import type { LibraryRow } from '@shared/rest/library'
import { useLibrary, usePage } from './api'
import { Cover } from './Cover'
import { pageOf } from './items'
import { usePaper } from './Rows'

const row = (id: string, title: string, format: string, version: number): LibraryRow => ({ key: `page:${id}`, id, own: true, page: true, pageId: id, title, format, version, by: '', mine: true, outside: false, revoked: false, audience: '', reach: 'you', link: '', viewerUrl: '', updatedAt: '' })

/** The picture of a page by its id, as large as the place it is in. */
export function PageCover({ id, title = '' }: { id: string; title?: string }) {
  const library = useLibrary()
  const listed = library.data && [...library.data.pages.rows, ...library.data.withMe.rows, ...library.data.byMe.rows].find((one) => pageOf(one) === id)
  // One that an agent made a moment ago is in no list yet.
  const page = usePage(library.isPending || listed ? undefined : id).data
  const box = useRef<HTMLSpanElement>(null)
  const [[wide, high], setSize] = useState<readonly [number, number]>([0, 0])
  useLayoutEffect(() => {
    const look = () => setSize([Math.round(box.current!.clientWidth), Math.round(box.current!.clientHeight)])
    look()
    const watch = new ResizeObserver(look)
    watch.observe(box.current!)
    return () => watch.disconnect()
  }, [])
  const paper = usePaper(wide, high)
  const shown = listed ?? (page && row(id, page.title || title, page.format, page.version))
  return (
    <span ref={box} className="block size-full">
      {shown && wide > 0 && <Cover row={shown} paper={paper} />}
    </span>
  )
}
