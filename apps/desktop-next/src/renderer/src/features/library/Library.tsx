import { AlertTriangle, FileX, LayoutGrid, List, ListFilter } from 'lucide-react'
import { type ReactNode, useDeferredValue, useMemo } from 'react'
import { Page, PageSearch, WaitingLines } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { setGallery, usePhone, useSettings, useSidebarShown } from '@/models/settings'
import { Button, EmptyState, IconButton, Popover, PopoverContent, PopoverTrigger, Select, Tabs, TabsList, TabsTrigger } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { useShare, useWholeLibrary } from './api'
import { ACCESS, everyRow, filtered, foundAt, KINDS, kindOf, makersOf, PLAIN, rowsIn, type Sort, SORTS, type Tab, tabOf, tabsFor } from './items'
import { setLook, useLook } from './look'
import { NewButton, Tiles } from './New'
import { useOpened } from './opened'
import { Rows } from './Rows'
import { Fresh, Viewer } from './Viewer'

export function LibraryPage({ tab: asked, open, v, edit }: { tab?: string; open?: string; v?: string; edit?: string }) {
  const tab = tabOf(asked)
  const library = useWholeLibrary()
  const all = useMemo(() => library.data && everyRow(library.data), [library.data])
  const listed = useMemo(() => (open && library.data ? foundAt(library.data, open) : undefined), [library.data, open])
  // A link names it, so it is read by its own id at once and does not wait for the lists.
  const linked = useShare(open?.startsWith('art_') && !listed ? open : undefined)
  if (open) {
    const back = () => navigate('library', { tab })
    // Your own page opens as yours, with Share and its versions, and only the lists know that it is.
    const row = listed ?? (linked.data?.mine && linked.data.page && (library.isPending || library.reading) ? undefined : linked.data)
    if (row) return <Viewer key={row.key} row={row} version={Number(v) || 0} editing={edit === '1'} onVersion={(next) => navigate('library', { tab, open, v: next ? String(next) : undefined })} onEditing={(on) => navigate('library', { tab, open, edit: on ? '1' : undefined })} back={back} />
    // A page made a moment ago is not in the list that was read before: it is read by its own id.
    if (/^(page:)?pag_/.test(open) && !library.isPending) return <Fresh key={open} id={open.replace('page:', '')} version={Number(v) || 0} back={back} />
    if (linked.error) return <EmptyState icon={AlertTriangle} title="Couldn't load the artifact" description={linked.error.message} action={<Button onClick={() => void linked.refetch()}>Try again</Button>} />
    if (linked.isLoading || library.isPending || library.reading) return <WaitingLines what="the artifact" />
    if (linked.data === null || library.data) return <Missing back={back} />
  }
  return <Gallery key={tab} tab={tab} library={library} all={all} />
}

/** A link to one that this person has no way to. It does not say which: nobody learns here that it exists. */
const Missing = ({ back }: { back(): void }) => (
  <EmptyState icon={FileX} title="This artifact isn't here" description="It was deleted, or it isn't shared with you. Ask the person who sent the link." action={<Button onClick={back}>See your artifacts</Button>} />
)

const EMPTY: Record<Tab, [title: string, description?: string]> = {
  recent: ['Nothing here yet', 'What you make and open shows here.'],
  yours: ["You haven't made any artifacts yet"],
  shared: ['Nothing shared with you yet'],
  org: ['Nothing shared with your organization yet', 'Share an artifact with everyone in your organization to show it here.'],
}
const NONE: readonly LibraryRow[] = []

function Gallery({ tab, library, all = NONE }: { tab: Tab; library: ReturnType<typeof useWholeLibrary>; all: readonly LibraryRow[] | undefined }) {
  // The sidebar has the same tabs, when it is there.
  const listed = useSidebarShown()
  const phone = usePhone()
  const { personal } = useAccess()
  const gallery = useSettings((s) => s.gallery)
  const look = useLook()
  const opened = useOpened()
  // The letters come first, then what they find.
  const query = useDeferredValue(look.query)
  const { kind, by, access, sort } = look
  const searching = !!query.trim()
  const rows = useMemo(() => rowsIn(all, tab, opened, searching), [all, tab, opened, searching])
  const makers = useMemo(() => makersOf(rows), [rows])
  const stopped = tab === 'yours' && rows.some((row) => row.revoked)
  // One that a tab does not offer does not count there.
  const who = tab !== 'yours' && makers.includes(by) ? by : ''
  const seen = tab === 'yours' ? access : 'all'
  const found = useMemo(() => filtered(rows, { query, kind, by: who, access: seen, sort }), [rows, query, kind, who, seen, sort])
  const kinds = useMemo(() => new Set(rows.map(kindOf)), [rows])

  const tabs = tabsFor(personal)
  const has = (one: Tab) => rowsIn(all, one, opened).length > 0
  const elsewhere = tabs.find(({ id }) => id !== tab && id !== 'recent' && has(id))
  const plain = !searching && kind === 'all' && !who && seen === 'all'

  let body: ReactNode
  if (library.isPending) body = gallery ? <WaitingCards /> : <WaitingLines what="your artifacts" />
  else if (library.error && !library.data) body = <EmptyState icon={AlertTriangle} title="Couldn't load your artifacts" description={library.error.message} action={<Button onClick={() => void library.refetch()}>Try again</Button>} />
  else if (found.length) body = <Rows key={`${gallery} ${sort} ${kind} ${who} ${seen}`} rows={found} tab={tab} cards={gallery} />
  // An older one can still be it.
  else if (library.reading) body = gallery ? <WaitingCards /> : <WaitingLines what="older artifacts" />
  else if (rows.length || !plain)
    body = (
      <EmptyState
        title="Nothing matches"
        description={seen === 'shared' || seen === 'public' ? 'Artifacts have Share, and so do cloud sessions with no project. What you share shows here, along with who can open it.' : undefined}
        action={
          searching && tab !== 'recent' ? (
            <Button onClick={() => navigate('library', { tab: 'recent' })}>Search everywhere</Button>
          ) : (
            <Button onClick={() => setLook({ ...PLAIN, sort })}>Clear filters</Button>
          )
        }
      />
    )
  else
    body = (
      <EmptyState
        className="py-16"
        title={EMPTY[tab][0]}
        description={EMPTY[tab][1]}
        action={tab === 'recent' && elsewhere && <Button onClick={() => navigate('library', { tab: elsewhere.id })}>{elsewhere.id === 'org' ? "See your organization's" : 'See what was shared with you'}</Button>}
      />
    )

  const type = <Select label="Type" className="min-w-0!" value={kind} onValueChange={(next) => setLook({ kind: next })} options={KINDS.filter(({ value }) => value === 'all' || value === kind || kinds.has(value))} />
  const whose =
    tab === 'yours' ? (
      <Select label="Access" className="min-w-0!" value={seen} onValueChange={(next) => setLook({ access: next })} options={ACCESS.filter(({ value }) => value !== 'stopped' || stopped || seen === value)} />
    ) : (
      <Select label="Made by" className="max-w-40 min-w-0!" value={who || ' '} onValueChange={(next) => setLook({ by: next.trim() })} options={[{ value: ' ', label: 'Anyone' }, ...makers.map((name) => ({ value: name, label: name }))]} />
    )
  const order = <Select label="Sort" className="min-w-0!" value={sort} onValueChange={(next: Sort) => setLook({ sort: next })} options={SORTS} />
  const layout = (
    <div role="group" aria-label="Layout" className="ml-auto flex shrink-0 gap-0.5">
      <IconButton icon={LayoutGrid} label="Gallery" aria-pressed={gallery} active={gallery} onClick={() => (setGallery(true), setLook({}))} />
      <IconButton icon={List} label="List" aria-pressed={!gallery} active={!gallery} onClick={() => (setGallery(false), setLook({}))} />
    </div>
  )
  // What hides something here, or puts it in another order. A phone has the choices behind one button, which says so.
  const narrowed = kind !== 'all' || !!who || seen !== 'all' || sort !== PLAIN.sort

  return (
    <Page title="Artifacts" wide actions={<NewButton />}>
      {!listed && (
        <div className="@container mb-5">
          <div className="scroll-x">
            <Tabs value={tab} onValueChange={(next) => navigate('library', { tab: next })}>
              <TabsList>
                {tabs.map((t) => (
                  <TabsTrigger key={t.id} value={t.id} aria-label={t.label}>
                    <span className="@max-[448px]:hidden">{t.label}</span>
                    <span className="@min-[448px]:hidden">{t.short}</span>
                  </TabsTrigger>
                ))}
              </TabsList>
            </Tabs>
          </div>
        </div>
      )}
      {tab === 'recent' && !searching && <Tiles />}
      {(rows.length > 0 || !plain || library.isPending) && (
        <div className="@container">
          <PageSearch
            label="Search artifacts"
            value={look.query}
            onChange={(e) => setLook({ query: e.target.value })}
            onKeyDown={(e) => e.key === 'Escape' && look.query && (e.preventDefault(), e.stopPropagation(), setLook({ query: '' }))}
            wrap={!phone}
            trailing={
              phone ? (
                <Popover>
                  <PopoverTrigger asChild>
                    <IconButton icon={ListFilter} label={narrowed ? 'Filters, on' : 'Filters'} tooltip={false} active={narrowed} />
                  </PopoverTrigger>
                  <PopoverContent align="end" className="flex w-72 flex-col gap-3 p-4">
                    {[type, whose, order].map((one) => (
                      <div key={one.props.label} className="flex items-center justify-between gap-3">
                        <span className="shrink-0 text-muted-foreground">{one.props.label}</span>
                        {one}
                      </div>
                    ))}
                    <div className="flex items-center justify-between gap-3">
                      <span className="text-muted-foreground">Layout</span>
                      {layout}
                    </div>
                  </PopoverContent>
                </Popover>
              ) : (
                <div className="flex min-w-0 items-center gap-2">
                  {type}
                  {whose}
                  {order}
                  {layout}
                </div>
              )
            }
          />
        </div>
      )}
      <div>{body}</div>
      {library.short && (
        <p className="flex items-center justify-center gap-2 pt-6 text-xs text-muted-foreground">
          Older artifacts didn't load.
          <Button size="sm" onClick={() => void library.again()}>
            Try again
          </Button>
        </p>
      )}
      {library.capped && found.length > 0 && <p className="pt-6 text-center text-xs text-faint">Only the newest 1,000 are here. Older ones are on the web.</p>}
    </Page>
  )
}

/** Cards in the shape of the ones to come. */
const WaitingCards = () => (
  <div role="status" aria-label="Loading your artifacts" className="animate-wait grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-5">
    {Array.from({ length: 6 }, (_, at) => (
      <div key={at} className="flex flex-col">
        <div className="aspect-[8/5] rounded-md bg-well" />
        <div className="flex h-14 flex-col gap-2 pt-3">
          <div className="h-2.5 w-3/5 rounded-xs bg-selected" />
          <div className="h-2 w-2/5 rounded-xs bg-selected" />
        </div>
      </div>
    ))}
  </div>
)
