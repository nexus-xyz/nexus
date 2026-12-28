import { Suspense, useEffect, useLayoutEffect, useRef } from 'react'
import { ArrowUpRight, ChevronLeft } from 'lucide-react'
import { NeedsAccount } from '@/features/needs-account'
import { navigate, replaceRoute, useRoute } from '@/models/navigation'
import { notify } from '@/models/notices'
import { cn } from '@/lib/cn'
import { Button, Icon, Tabs, TabsList, TabsTrigger, ViewBar } from '@/ui'
import { onWebsite } from './onWebsite'
import { isWide, leaves, shown, usePages, useTurns } from './pages'
import { Row as Line, Section as Card, Waiting } from './parts'
import { scrollForTab, tabsFit } from './tabs'
import { useWeb } from './web'

/** How far down each section was. */
const scrolls = new Map<string, number>()

/** The settings. Each section comes from its own feature (`defineSettingsSection`). */
export function Settings({ section, row: asked }: { section?: string; row?: string }) {
  const { access, open, place, row } = usePages(section, asked)
  const web = useWeb()
  const turns = useTurns()
  const Section = open?.component

  // A link to a row: wait for it (the page loads and then asks Gateway), bring it into view and mark it for a moment.
  const body = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const root = body.current
    if (!row || !root) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const find = () => {
      const found = root.querySelector<HTMLElement>(`[data-anchor="${CSS.escape(row)}"]`)
      if (!found || timer) return
      observer.disconnect()
      found.scrollIntoView({ block: 'center' })
      // The whole card, or a row a little past its words.
      const card = found.querySelector('[data-card]')
      const mark = card ? ['flash-found'] : ['flash-found', '[--found-room:4px_-8px]', '[--found-corner:var(--radius-sm)]']
      const marked = card ?? found
      marked.classList.add(...mark)
      // The row, not its button: the Enter that brought the person here must not press it. The next Tab goes on from here.
      found.tabIndex = -1
      found.classList.add('outline-none')
      found.focus({ preventScroll: true })
      timer = setTimeout(() => marked.classList.remove(...mark), 1600)
    }
    const observer = new MutationObserver(find)
    observer.observe(root, { childList: true, subtree: true })
    find()
    return () => {
      observer.disconnect()
      clearTimeout(timer)
    }
  }, [row, open?.id])

  const id = open?.id
  const scope = place?.row.scope
  // A section comes back as far down as it was left, once it is that tall again.
  useEffect(() => {
    const root = body.current
    if (!root || !id) return
    shown.set('last', id)
    if (scope) shown.set(scope, id)
    if (row) return
    const to = scrolls.get(id) ?? 0
    root.scrollTop = 0
    const restore = () => {
      if (root.scrollHeight - root.clientHeight < to) return
      observer.disconnect()
      root.scrollTop = to
    }
    const observer = new MutationObserver(restore)
    observer.observe(root, { childList: true, subtree: true })
    restore()
    const note = () => scrolls.set(id, root.scrollTop)
    const stop = () => observer.disconnect()
    root.addEventListener('scroll', note, { passive: true })
    root.addEventListener('wheel', stop, { passive: true })
    return () => {
      stop()
      root.removeEventListener('scroll', note)
      root.removeEventListener('wheel', stop)
    }
  }, [row, id, scope])

  // On a phone the open tab can be past the edge of the row of tabs.
  useLayoutEffect(() => {
    const root = body.current
    if (!root || !id) return
    let frame = 0
    const place = () => {
      const tab = root.querySelector<HTMLElement>('[data-over] [role=tab][data-state=active]')
      const list = tab?.parentElement
      if (!tab || !list) return
      const max = Math.max(0, list.scrollWidth - list.clientWidth)
      list.toggleAttribute('data-fits', tabsFit(list.scrollWidth, list.clientWidth))
      list.scrollLeft = scrollForTab({ left: tab.offsetLeft, width: tab.offsetWidth, view: list.clientWidth, max })
    }
    const soon = () => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(place)
    }
    place()
    soon()
    const list = root.querySelector<HTMLElement>('[data-over] [role=tab][data-state=active]')?.parentElement
    const sized = new ResizeObserver(soon)
    if (list) sized.observe(list)
    let gone = false
    void document.fonts?.ready.then(() => !gone && soon())
    return () => {
      gone = true
      cancelAnimationFrame(frame)
      sized.disconnect()
    }
  }, [id])

  // The address says the page that is open: also for an old name of it, and when this person may not see the one asked for.
  // GitHub and the connected services bring the person back with what came of it (`notice`, `error`), and the one it was about.
  const { notice, error, open: about } = useRoute().params as { notice?: string; error?: string; open?: string }
  useEffect(() => {
    if (!id || !access.known) return
    if (notice || error) notify((error || notice)!.slice(0, 300), { tone: error ? 'error' : 'success' })
    const to = row ?? about
    if (section !== id || notice || error || about) replaceRoute('settings', { section: id, ...(to && { row: to }) })
  }, [id, access.known, section, row, notice, error, about])

  const under = open?.under !== undefined
  const wide = isWide(place, open)
  const more = open && access.signedIn ? onWebsite(open.id, access) : []
  const links = under ? [] : [...(place?.under ?? []), ...(place?.web.filter((one) => one.listed !== false) ?? [])]
  return (
    <>
      <ViewBar>
        <h1 className="sr-only">Settings</h1>
      </ViewBar>
      <div ref={body} className="scroll-y min-h-0 flex-1">
        {/* 680 for a page, and 984 for one that is a table, with 56 at its sides. */}
        <div className={cn('mx-auto px-14 pt-3 pb-16 has-[[data-one]]:[&>[data-over]]:hidden max-lg:px-6', wide ? 'max-w-274' : 'max-w-198')}>
          {under && place && (
            <Button data-over variant="ghost" size="sm" icon={ChevronLeft} className="-mt-2 mb-1 -ml-2 text-muted-foreground hover:text-foreground" onClick={() => navigate('settings', { section: place.pages[0]!.id })}>
              {place.label}
            </Button>
          )}
          <h2 data-over className="mb-5 text-lg font-semibold text-foreground">
            {under ? open.label : place?.label}
          </h2>
          {place && !under && place.pages.length > 1 && open && (
            <Tabs data-over value={open.id} onValueChange={(id) => replaceRoute('settings', { section: id })} className="-mt-1 mb-6">
              {/* More tabs than a phone is wide: they scroll, and the side with more fades. */}
              <TabsList className="scroll-x scroll-edges-x max-w-full [&>[role=tab]]:shrink-0">
                {place.pages.map((one) => (
                  <TabsTrigger key={one.id} value={one.id}>
                    {one.label}
                    {leaves(one.id) && <Icon icon={ArrowUpRight} size={13} className="ml-1 text-faint" />}
                  </TabsTrigger>
                ))}
              </TabsList>
            </Tabs>
          )}
          {open?.account && !access.signedIn ? (
            <NeedsAccount what="setting" />
          ) : (
            <div>
              <Suspense fallback={<Waiting />}>{Section && <Section key={`${open.id}:${access.org}:${turns}`} />}</Suspense>
            </div>
          )}
          {more.length > 0 && (
            <div data-over>
              <Card>
                {more.map(({ label, path }) => (
                  <Line key={path} label={label} open={() => web.open(path)} away />
                ))}
              </Card>
            </div>
          )}
          {links.length > 0 && (
            <div data-over>
              <Card>
                {links.map((one) =>
                  'path' in one ? (
                    <Line key={one.id} label={one.label} hint={one.hint} open={() => web.open(one.path)} away />
                  ) : (
                    <Line key={one.id} label={one.label} hint={one.under} open={() => navigate('settings', { section: one.id })} away={leaves(one.id)} />
                  ),
                )}
              </Card>
            </div>
          )}
        </div>
      </div>
    </>
  )
}
