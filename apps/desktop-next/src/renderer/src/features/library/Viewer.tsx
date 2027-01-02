import { ArrowLeft, ChevronLeft } from 'lucide-react'
import { useState } from 'react'
import { Page } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { openTool } from '@/models/pane'
import { usePhone } from '@/models/settings'
import { showArtifact, useMakerOf } from '@/models/workbench/artifacts'
import { Button, IconButton, Select } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { Actions, exported, type Open } from './Actions'
import { usePage, useThreads } from './api'
import { CommentsButton } from './CommentsButton'
import { EditButton, inPlace, mayEdit, PageEdit } from './Editing'
import type { Units } from './exports'
import { noteCanvas, useOpened } from './opened'
import { Waiting } from './PageFrame'
import { PageView } from './PageView'
import { canRemix, Remix } from './Remix'
import { ShareDialog } from './Share'
import { SharedSession } from './SharedSession'
import { usePointing } from './usePointing'

const Back = ({ back }: { back(): void }) =>
  usePhone() ? null : (
    <Button size="sm" variant="ghost" icon={ChevronLeft} onClick={back}>
      Artifacts
    </Button>
  )
/** On a phone the way back is where it is on every page, before the name. */
const PhoneBack = ({ back }: { back(): void }) => (usePhone() ? <IconButton icon={ArrowLeft} label="Back to Artifacts" onClick={back} /> : null)

/** One thing of the Library, in its place. */
export function Viewer({ row, version: asked, editing, onVersion, onEditing, back }: { row: LibraryRow; version: number; editing: boolean; onVersion(version: number): void; onEditing(on: boolean): void; back(): void }) {
  /** The page behind the row: its own, or the one a share shows. */
  const page = row.page ? (row.own ? row.id : row.pageId) : undefined
  const comments = useThreads(page)
  const [open, setOpen] = useState(false)
  const [pointing, setPointing] = usePointing(!!page && !comments.none, () => setOpen(true))
  const [share, setShare] = useState(false)
  const [units, setUnits] = useState<Units>()
  const session = useMakerOf(row.key)
  // 0: the latest. An address can name a version that is not there.
  const may = !!page && mayEdit(row)
  /** A design and a deck are edited where they are. Any other page is edited as text, in place of the page. */
  const canvas = useOpened((all) => !!all[page ?? '']?.canvas) && inPlace(row.format)
  const version = !editing && row.own && Number.isInteger(asked) && asked > 0 && asked < row.version ? asked : 0
  const shown: Open = { version: version || row.version, units, close: back, onVersion }
  if (editing && may && !canvas)
    return (
      <Page title={row.title} fill lead={<PhoneBack back={back} />} actions={<Back back={back} />}>
        <PageEdit page={page} title={row.title} format={row.format} row={row.own ? row : undefined} onCanvas={(kind) => noteCanvas(page, kind)} onDone={() => onEditing(false)} />
      </Page>
    )
  return (
    <Page
      title={row.title}
      fill
      lead={<PhoneBack back={back} />}
      actions={
        <>
          <Back back={back} />
          {/* A phone has no room for the versions and Share: both are in the ⋯ too. */}
          {row.own && row.version > 1 && !editing && (
            <Select className="max-sm:hidden" label="Version" value={String(version)} onValueChange={(v) => onVersion(Number(v))} options={[{ value: '0', label: `Latest (v${row.version})` }, ...Array.from({ length: row.version - 1 }, (_, i) => ({ value: String(row.version - 1 - i), label: `Version ${row.version - 1 - i}` }))]} />
          )}
          {!comments.none && <CommentsButton threads={comments.threads} open={open} onOpen={(on) => (setOpen(on), on || setPointing(false))} />}
          {session && (
            <Button
              size="sm"
              onClick={() => {
                showArtifact(session, row.key)
                navigate('session', { session })
                openTool(session, 'artifacts')
              }}
            >
              Open in session
            </Button>
          )}
          {canRemix(row) && <Remix share={row.id} />}
          {may && !editing && <EditButton onEdit={() => onEditing(true)} />}
          {row.own && (
            <Button size="sm" className="max-sm:hidden" onClick={() => setShare(true)}>
              Share
            </Button>
          )}
          <Actions row={row} open={shown} />
        </>
      }
    >
      {row.page ? <PageView at={{ kind: row.own ? 'page' : 'share', id: row.id, title: row.title, version, latest: row.version }} page={page} comments={comments} open={open} onOpen={setOpen} pointing={pointing} onPointing={setPointing} asks={{ onUnits: setUnits }} edit={may ? { format: row.format, on: editing, set: onEditing } : undefined} /> : <SharedSession id={row.id} />}
      {share && <ShareDialog page={exported(row, shown)} close={() => setShare(false)} />}
    </Page>
  )
}

/** A page by its id alone, that no list has yet. */
export function Fresh({ id, version, back }: { id: string; version: number; back(): void }) {
  const page = usePage(id)
  const comments = useThreads(id)
  const [open, setOpen] = useState(false)
  const [pointing, setPointing] = usePointing(!comments.none, () => setOpen(true))
  const title = page.data?.title || 'Page'
  return (
    <Page
      title={title}
      fill
      lead={<PhoneBack back={back} />}
      actions={
        <>
          <Back back={back} />
          {!comments.none && <CommentsButton threads={comments.threads} open={open} onOpen={(on) => (setOpen(on), on || setPointing(false))} />}
        </>
      }
    >
      {page.isPending ? <Waiting /> : <PageView at={{ kind: 'page', id, title, version: Number.isInteger(version) && version > 0 && version < (page.data?.version ?? 0) ? version : 0, latest: page.data?.version ?? 0 }} page={id} comments={comments} open={open} onOpen={setOpen} pointing={pointing} onPointing={setPointing} />}
    </Page>
  )
}
