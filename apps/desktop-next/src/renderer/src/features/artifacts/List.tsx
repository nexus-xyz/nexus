import { AlertTriangle, CirclePlay, Image, type LucideIcon, X } from 'lucide-react'
import { Suspense, useMemo, useState } from 'react'
import { MediaViewer } from '@/features/files'
import { SentFiles } from '@/features/session'
import { everyRow, Item, search, useLibrary } from '@/features/library'
import { WaitingLines } from '@/features/settings'
import type { Picture } from '@/models/sessions'
import { pageKey, showWholeLibrary, useArtifact } from '@/models/workbench/artifacts'
import { Button, EmptyState, Icon, SearchField } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import type { Made, Media } from './made'
import { openArtifact } from './open'

/** A page the session made that the Library does not list yet. */
const unlisted = ({ id, title }: Made): LibraryRow => ({ key: pageKey(id), id, own: true, page: true, pageId: id, title: title ?? 'Nexus page', format: 'html', version: 0, by: 'You', mine: true, outside: false, revoked: false, audience: '', reach: 'you', link: '', viewerUrl: '', updatedAt: '' })

/** The pictures that show before "Show all": a session of browser work can have hundreds. */
const FEW = 8

/** The Library, fit to the pane. When the session made something it starts with that. */
export function List({ session, made, pictures, media, reading }: { session: string; made: readonly Made[]; pictures: readonly Picture[]; media: Media; reading: boolean }) {
  const library = useLibrary()
  const { all, last } = useArtifact(session)
  const [query, setQuery] = useState('')
  const [allPictures, setAllPictures] = useState(false)
  const videos = media.videos.length
  const allOfThem = pictures.length + media.pictures.length
  const some = made.length > 0 || allOfThem + videos > 0
  const here = some && !all
  const rows = useMemo(() => {
    const listed = library.data ? everyRow(library.data) : []
    const mine = made.map((one) => listed.find((row) => row.own && row.id === one.id) ?? unlisted(one))
    return here ? mine : [...mine.filter((row) => !listed.includes(row)), ...listed]
  }, [library.data, made, here])
  const found = search(rows, query)
  return (
    <>
      <div className="flex shrink-0 flex-col gap-2 px-3 pt-3">
        <SearchField aria-label="Search titles and people" placeholder="Search titles and people" value={query} onChange={(e) => setQuery(e.target.value)} />
        {some && (
          <div className="flex h-7 items-center gap-2 text-xs text-muted-foreground">
            {here ? (
              <Button size="sm" aria-label="This session: show everything instead" onClick={() => showWholeLibrary(session, true)}>
                This session
                <Icon icon={X} size={12} />
              </Button>
            ) : (
              <Button size="sm" variant="ghost" onClick={() => showWholeLibrary(session, false)}>
                Only this session
              </Button>
            )}
          </div>
        )}
      </div>
      <div className="scroll-y min-h-0 flex-1 px-5 pt-2 pb-4">
        {here && videos > 0 && !query && (
          <section aria-label="Videos" className="mb-4 flex flex-col gap-1">
            <h3 className="text-xs font-medium text-faint">Videos{!reading && ` · ${videos}`}</h3>
            <MediaRows session={session} paths={media.videos} icon={CirclePlay} />
          </section>
        )}
        {here && allOfThem > 0 && !query && (
          <section aria-label="Pictures" className="mb-4 flex flex-col items-start gap-2">
            <h3 className="text-xs font-medium text-faint">Pictures{!reading && ` · ${allOfThem}`}</h3>
            <SentFiles images={allPictures ? pictures : pictures.slice(0, FEW)} files={[]} start />
            {pictures.length > FEW && !allPictures && (
              <Button size="sm" variant="ghost" onClick={() => setAllPictures(true)}>
                Show all{!reading && ` ${pictures.length}`}
              </Button>
            )}
            <MediaRows session={session} paths={media.pictures} icon={Image} />
          </section>
        )}
        {!here && (library.isPending || (reading && !all)) ? (
          <WaitingLines what="your Artifacts" />
        ) : !here && library.error && !library.data ? (
          <EmptyState icon={AlertTriangle} title="Couldn't load your Artifacts" description={library.error.message} action={<Button onClick={() => void library.refetch()}>Try again</Button>} />
        ) : found.length ? (
          <ul className="animate-fade flex flex-col gap-px">
            {found.map((row) => (
              <Item key={row.key} row={row} marked={row.key === last} onOpen={() => openArtifact(session, row.key)} />
            ))}
          </ul>
        ) : here && !query ? null : query ? (
          <EmptyState title={here ? 'No artifacts from this session' : 'Nothing matches'} description={here ? 'To see all artifacts, clear the “This session” filter.' : 'Try another word.'} />
        ) : (
          <EmptyState title="No artifacts yet" description="Ask for a page, a dashboard or a write-up. It opens here." />
        )}
      </div>
    </>
  )
}

/** Files by name: they are read only when the person opens one. */
function MediaRows({ session, paths, icon }: { session: string; paths: readonly string[]; icon: LucideIcon }) {
  const [shown, setShown] = useState<number>()
  if (!paths.length) return null
  return (
    <>
      <ul className="-mx-2 flex flex-col gap-px self-stretch">
        {paths.map((path, at) => (
          <li key={path}>
            <button type="button" title={path} onClick={() => setShown(at)} className="flex h-8 w-full items-center gap-2 rounded-md px-2 text-left text-sm text-foreground hover:bg-hover focus-visible:bg-hover">
              <Icon icon={icon} className="text-icon" />
              <span className="min-w-0 truncate">{path.slice(path.lastIndexOf('/') + 1)}</span>
            </button>
          </li>
        ))}
      </ul>
      {shown !== undefined && paths[shown] && (
        <Suspense>
          <MediaViewer session={session} paths={paths} at={shown} move={setShown} close={() => setShown(undefined)} />
        </Suspense>
      )}
    </>
  )
}
