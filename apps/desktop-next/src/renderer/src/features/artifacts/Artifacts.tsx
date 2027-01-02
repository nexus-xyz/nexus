import { useQueryClient } from '@tanstack/react-query'
import { ChevronDown, ChevronLeft, ChevronRight, LibraryBig } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { Actions, canRemix, CommentsButton, EditButton, exported, inPlace, mayEdit, PageEdit, PageView, Remix, noteCanvas, ShareDialog, SharedSession, type Units, useLibrary, useOpened, usePage, usePointing, useThreads, Waiting } from '@/features/library'
import { setMaximized, usePane } from '@/models/pane'
import { useLive, useWhole } from '@/models/sessions'
import { editArtifact, pageKey, showArtifacts, showVersion, useArtifact } from '@/models/workbench/artifacts'
import { pauseFollowing } from '@/models/workbench/follow'
import { Button, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuLabel, MenuSeparator, MenuTrigger } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { List } from './List'
import { type Made, madeIn, mediaIn, picturesIn, step } from './made'
import { openArtifact, startsFull } from './open'

/** The pages of the session, and the rest of the Library, beside the conversation. */
export function Artifacts({ session }: { session: string }) {
  // A page from an older part of the session is in the list too.
  const reading = useWhole(session) === 'reading'
  const made = useLive(session, (live) => madeIn(live.settled))
  const pictures = useLive(session, (live) => picturesIn(live.settled))
  const media = useLive(session, (live) => mediaIn(live.settled))
  const { open } = useArtifact(session)
  const box = useRef<HTMLDivElement>(null)
  // A press inside a page reaches the page only. The window then says that the frame has the cursor.
  useEffect(() => {
    const away = () => box.current?.contains(document.activeElement) && document.activeElement?.tagName === 'IFRAME' && pauseFollowing(session)
    window.addEventListener('blur', away)
    return () => window.removeEventListener('blur', away)
  }, [session])
  // What the agent writes is in the Library too.
  const client = useQueryClient()
  const written = made[0]?.write
  const before = useRef(written)
  useEffect(() => {
    if (before.current !== written) void client.invalidateQueries({ queryKey: ['library'], exact: true })
    before.current = written
  }, [client, written])
  return (
    <div ref={box} className="flex h-full min-h-0 flex-col">
      {open ? <Opened key={open} session={session} open={open} made={made} reading={reading} /> : <List session={session} made={made} pictures={pictures} media={media} reading={reading} />}
    </div>
  )
}

function Opened({ session, open, made, reading }: { session: string; open: string; made: readonly Made[]; reading: boolean }) {
  const library = useLibrary()
  const id = open.startsWith('page:') ? open.slice(5) : undefined
  const mine = made.find((one) => one.id === id)
  const listed = library.data && [...library.data.pages.rows, ...library.data.withMe.rows, ...library.data.byMe.rows].find((row) => row.key === open)
  const page = usePage(id, mine?.write)
  const about = id ?? (listed?.page ? listed.pageId : undefined)
  const comments = useThreads(about)
  const [asides, setAsides] = useState(false)
  const [pointing, setPointing] = usePointing(!!about && !comments.none, () => setAsides(true))
  const [share, setShare] = useState(false)
  const [units, setUnits] = useState<Units>()
  const { version: asked = 0, editing } = useArtifact(session)

  const title = page.data?.title || listed?.title || mine?.title || 'Nexus page'
  const latest = page.data?.version ?? listed?.version ?? 0
  const own = !!id && (!!listed?.own || !!mine || comments.owner)
  // A page that no list has yet acts as one of the person's own: Gateway still decides.
  const row: LibraryRow | undefined = listed ?? (id ? { key: open, id, own, page: true, pageId: id, title, format: page.data?.format ?? 'html', version: latest, by: '', mine: own, outside: false, revoked: false, audience: '', reach: 'you', link: '', viewerUrl: '', updatedAt: '' } : undefined)
  // Not before its format is known: a whiteboard and a sheet are no text.
  const edits = !!about && !!row && !!(listed || page.data) && mayEdit({ ...row, own })
  // A design and a deck are edited where they are.
  const canvas = useOpened((all) => !!all[about ?? '']?.canvas) && inPlace(row?.format)
  if (edits && editing && !canvas) return <PageEdit page={about} title={title} format={row.format} row={own ? { ...row, own } : undefined} session={session} onCanvas={(kind) => noteCanvas(about, kind)} onDone={() => editArtifact(session, false)} />
  const edited = edits && !!editing
  const version = edited ? 0 : asked
  const shown = version || latest
  const now = { version: shown, units, close: () => showArtifacts(session), onVersion: (to: number) => showVersion(session, to || undefined) }
  const older = step(shown, latest, -1)
  const newer = step(shown, latest, 1)

  return (
    <>
      <div className="@container shrink-0">
        <div className="flex h-10 phone:h-12 items-center gap-1 border-b border-border px-2">
          <IconButton size="sm" icon={ChevronLeft} label="All artifacts" onClick={() => showArtifacts(session)} />
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm" variant="ghost" className="min-w-0 shrink! px-1.5">
                <span className="min-w-0 truncate">{title}</span>
                <Icon icon={ChevronDown} size={14} className="text-icon" />
              </Button>
            </MenuTrigger>
            <MenuContent width={260}>
              {made.length > 0 && <MenuLabel>This session{!reading && ` · ${made.length}`}</MenuLabel>}
              {made.map((one) => (
                <MenuCheckItem key={one.id} checked={one.id === id} onSelect={() => openArtifact(session, pageKey(one.id))}>
                  {one.id === id ? title : (one.title ?? 'Nexus page')}
                </MenuCheckItem>
              ))}
              {made.length > 0 && <MenuSeparator />}
              <MenuItem icon={LibraryBig} onSelect={() => showArtifacts(session)}>
                All artifacts
              </MenuItem>
            </MenuContent>
          </Menu>
          <span className="flex-1" />
          {/* On a phone the name needs the room: the versions and Share are in the ⋯ too. */}
          {id && latest > 1 && !edited && (
            <span className="flex shrink-0 items-center text-xs text-muted-foreground phone:hidden">
              <IconButton size="sm" icon={ChevronLeft} label={older === undefined ? 'This is the first version' : 'Older version'} disabled={older === undefined} onClick={() => showVersion(session, older)} />
              <span className="tabular-nums @max-md:sr-only">
                v{shown} of {latest}
              </span>
              <IconButton size="sm" icon={ChevronRight} label={newer === undefined ? 'This is the newest version' : 'Newer version'} disabled={newer === undefined} onClick={() => showVersion(session, newer || undefined)} />
            </span>
          )}
          {!comments.none && <CommentsButton threads={comments.threads} open={asides} onOpen={(on) => (setAsides(on), on || setPointing(false))} />}
          {row && <Actions row={row} open={now} />}
          {edits && !edited && <EditButton onEdit={() => editArtifact(session, true)} />}
          {own && (
            <Button size="sm" className="phone:hidden" onClick={() => setShare(true)}>
              Share
            </Button>
          )}
          {canRemix(row) && <Remix share={row.id} />}
        </div>
      </div>
      <div className="min-h-0 flex-1">
        {row && !row.page ? (
          <SharedSession id={row.id} />
        ) : (id ? page.isPending : library.isPending) || !row ? (
          <Waiting />
        ) : (
          <PageView at={{ kind: id ? 'page' : 'share', id: row.id, title, version, latest }} page={about} comments={comments} session={mine ? session : undefined} open={asides} onOpen={setAsides} pointing={pointing} onPointing={setPointing} asks={{ onUnits: setUnits, onCanvas: () => startsFull(open) && setMaximized(session, true), onFull: () => setMaximized(session, !usePane.getState().max[session]), onEscape: () => setMaximized(session, false) }} edit={edits ? { format: row.format, on: edited, set: (on) => editArtifact(session, on) } : undefined} />
        )}
      </div>
      {share && row && <ShareDialog page={exported(row, now)} close={() => setShare(false)} />}
    </>
  )
}
