import { useQueryClient } from '@tanstack/react-query'
import { MoreHorizontal } from 'lucide-react'
import { type ComponentType, type ReactNode, useState } from 'react'
import { confirm, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { ContextMenu, ContextMenuItem, ContextMenuSeparator, IconButton, Menu, MenuContent, MenuItem, type MenuItemProps, MenuSeparator, MenuTrigger } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { AddToSession } from './AddToSession'
import { useQueries } from './data/api'
import type { Exported } from './Export'
import { fileName, type Units } from './exports'
import { pageOf } from './items'
import { dropOpened } from './opened'
import { FRAMES } from './PageFrame'
import { ShareDialog } from './Share'
import { Versions } from './Versions'

/** The artifact as it is on screen, when it is open. */
export interface Open {
  /** The version that shows, and what the page says it is made of. */
  version: number
  units?: Units
  /** After it was deleted. */
  close(): void
  onVersion(version: number): void
}

export const exported = (row: LibraryRow, open?: Pick<Open, 'version' | 'units'>): Exported => ({ id: row.pageId || row.id, title: row.title, format: row.format, version: open?.version || row.version, units: open?.units })

/** Everything a row can do, for its ⋯ and for a right click. The dialogs stand beside the menu, which is gone by then. */
function useActions(row: LibraryRow, open?: Open) {
  const web = useWeb()
  const client = useQueryClient()
  const { role } = useAccess()
  // Only the artifact on the screen: a list would ask for each of its rows.
  const page = open && row.page ? row.pageId || row.id : undefined
  const queries = useQueries(page)
  const [shows, setShows] = useState<'share' | 'export' | 'add' | 'versions'>()
  const close = () => setShows(undefined)
  // The sharer, or an owner or admin of the organization the share is in.
  const manages = !row.own && !row.revoked && (row.mine || (role !== 'member' && !row.outside))
  const failed = (what: string) => (error: Error) => notify(`${what} ${error.message}`, { tone: 'error' })

  const copy = async () => {
    // A page of your own has no link in the list: its newest share holds it.
    const link = row.link || (await call('pages.sharing', { id: row.id })).shares[0]?.link
    if (!link) return notify('This item has no working link. Choose Share to create one.')
    await navigator.clipboard.writeText(new URL(link, web.url('/')).href)
    notify("Link copied. This doesn't change who can open it.")
  }
  const stop = () => confirm({ title: 'Stop sharing this link?', body: 'This link will stop working. Other links and the original stay available.', action: 'Stop sharing', danger: true, run: () => call('library.stopSharing', { id: row.id }) })
  const remove = () =>
    confirm({
      title: 'Delete this Artifact?',
      body: "This permanently deletes the Artifact and every version. This can't be undone.",
      action: 'Delete Artifact',
      danger: true,
      run: async () => {
        await call('library.deletePage', { id: row.id })
        dropOpened(pageOf(row))
        open?.close()
      },
    })
  const copyText = () =>
    void call('library.markdown', { id: row.id })
      .then((text) => navigator.clipboard.writeText(text))
      .then(() => notify('Copied the Markdown.', { tone: 'success' }), failed("Couldn't copy the Markdown."))
  const download = () =>
    void call('library.markdown', { id: row.id })
      .then((text) => call('app.saveText', { name: fileName(row.title, 'md'), text }))
      .then((saved) => saved && notify('Saved the Markdown.', { tone: 'success' }), failed("Couldn't download the Markdown."))

  const items = (Item: ComponentType<MenuItemProps>, Line: ComponentType): ReactNode => (
    <>
      {!row.revoked && <Item onSelect={() => setShows('add')}>Add to a session…</Item>}
      {(row.own || row.link) && !row.revoked && <Item onSelect={() => void copy().catch(failed("Couldn't load this item."))}>Copy link</Item>}
      {open && row.page && <Item onSelect={() => void client.invalidateQueries({ queryKey: FRAMES })}>Reload</Item>}
      {!!queries.data?.queries.length && <Item onSelect={() => openOverlay('page-data', { id: page!, title: row.title })}>Data…</Item>}
      {(row.own || (!row.page && !row.revoked)) && <Line />}
      {row.own && <Item onSelect={() => setShows('share')}>Share…</Item>}
      {row.own && <Item onSelect={() => setShows('export')}>Export…</Item>}
      {row.own && <Item onSelect={() => setShows('versions')}>Version history…</Item>}
      {!row.page && !row.revoked && <Item onSelect={copyText}>Copy as Markdown</Item>}
      {!row.page && !row.revoked && <Item onSelect={download}>Download Markdown…</Item>}
      {(manages || row.own) && <Line />}
      {manages && row.guests && <Item onSelect={() => openOverlay('share-outside', { id: row.id, title: row.title })}>Manage access…</Item>}
      {manages && (
        <Item destructive onSelect={stop}>
          Stop sharing…
        </Item>
      )}
      {row.own && (
        <Item destructive onSelect={remove}>
          Delete Artifact…
        </Item>
      )}
    </>
  )
  const dialogs = (
    <>
      {(shows === 'share' || shows === 'export') && <ShareDialog page={exported(row, open)} start={shows} close={close} />}
      {shows === 'add' && <AddToSession row={row} close={close} />}
      {shows === 'versions' && <Versions row={row} close={close} onOpen={(version) => (open ? open.onVersion(version) : navigate('library', { open: row.key, v: version ? String(version) : undefined }))} />}
    </>
  )
  return { items, dialogs }
}

const More = ({ title, open, focus, children }: { title: string; open?: boolean; focus?: boolean; children: ReactNode }) => (
  <Menu defaultOpen={open}>
    <MenuTrigger asChild>
      <IconButton size="sm" icon={MoreHorizontal} label={`Actions for ${title}`} tooltip={false} autoFocus={focus} />
    </MenuTrigger>
    <MenuContent align="end">{children}</MenuContent>
  </Menu>
)

/** The ⋯ of the artifact that is open. */
export function Actions({ row, open }: { row: LibraryRow; open?: Open }) {
  const { items, dialogs } = useActions(row, open)
  return (
    <>
      {dialogs}
      <More title={row.title}>{items(MenuItem, MenuSeparator)}</More>
    </>
  )
}

// A long list draws a card in the time of a frame. So there a menu is made once somebody comes near it.

/** The ⋯ of a card. */
export function CardActions({ row }: { row: LibraryRow }) {
  const [near, setNear] = useState<'pointer' | 'focus' | 'press'>()
  if (near) return <Made row={row} open={near === 'press'} focus={near !== 'pointer'} />
  // A finger is there and pressing at once.
  return <IconButton size="sm" icon={MoreHorizontal} label={`Actions for ${row.title}`} tooltip={false} aria-haspopup="menu" onPointerEnter={(e) => e.pointerType !== 'touch' && setNear('pointer')} onFocus={(e) => e.currentTarget.matches(':focus-visible') && setNear('focus')} onClick={() => setNear('press')} />
}
function Made({ row, open, focus }: { row: LibraryRow; open: boolean; focus: boolean }) {
  const { items, dialogs } = useActions(row)
  return (
    <>
      {dialogs}
      <More title={row.title} open={open} focus={focus}>
        {items(MenuItem, MenuSeparator)}
      </More>
    </>
  )
}
/** One right-click menu for a whole list: `row` is the one under the pointer. */
export function ListMenu({ row, children }: { row: LibraryRow; children: ReactNode }) {
  const { items, dialogs } = useActions(row)
  return (
    <>
      {dialogs}
      <ContextMenu content={items(ContextMenuItem, ContextMenuSeparator)}>{children}</ContextMenu>
    </>
  )
}

/** A row of a list, with the same actions behind its ⋯ (`more`) and a right click. A link that was turned off has none. */
export function WithActions({ row, children }: { row: LibraryRow; children(more: ReactNode): ReactNode }) {
  const { items, dialogs } = useActions(row)
  if (row.revoked) return children(null)
  return (
    <>
      {dialogs}
      <ContextMenu content={items(ContextMenuItem, ContextMenuSeparator)}>{children(<More title={row.title}>{items(MenuItem, MenuSeparator)}</More>)}</ContextMenu>
    </>
  )
}
